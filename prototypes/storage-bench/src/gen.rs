//! Seeded synthetic generator for sizes S, M and L (DESIGN.md "Datasets", recalibrated by the
//! real-repository measurement; see NOTES.md "Generator calibration").

use crate::model::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub const CHECKPOINT_EVERY: i64 = 64;

#[derive(Clone, Debug, serde::Serialize)]
pub struct SizeParams {
    pub name: &'static str,
    pub repos: usize,
    pub services: usize,
    pub files: usize,
    pub flows: usize,
    pub entities: usize,
    pub rel_claims: usize,
    pub attr_claims: usize,
    pub commits: usize,
    pub categories_per_repo: usize,
    /// mean spine-to-spine calls per spine function (path-count knob)
    pub spine_out: f64,
    pub window: usize,
    pub p_back: f64,
    pub p_host: f64,
}

impl SizeParams {
    pub fn for_size(s: &str) -> SizeParams {
        let base = SizeParams {
            name: "S",
            repos: 1,
            services: 5,
            files: 1000,
            flows: 200,
            entities: 5000,
            rel_claims: 12_000,
            attr_claims: 4_000,
            commits: 100,
            categories_per_repo: 20,
            spine_out: 1.7,
            window: 12,
            p_back: 0.05,
            p_host: 0.12,
        };
        match s {
            "S" => base,
            "M" => SizeParams {
                name: "M",
                repos: 3,
                services: 30,
                files: 8000,
                flows: 1600,
                entities: 40_000,
                rel_claims: 100_000,
                attr_claims: 33_000,
                commits: 1000,
                ..base
            },
            "L" => SizeParams {
                name: "L",
                repos: 10,
                services: 150,
                files: 24_000,
                flows: 4800,
                entities: 200_000,
                rel_claims: 650_000,
                attr_claims: 216_000,
                commits: 1000,
                ..base
            },
            other => panic!("unknown size {other}"),
        }
    }
}

/// Everything the harness needs: rows, write pools and seeded parameters.
pub struct Dataset {
    pub name: String,
    pub seed: u64,
    pub synthetic_notes: Vec<String>,
    pub initial: InitialLoad,
    pub history: Vec<CommitWrite>,
    pub w2_1pct: Vec<CommitWrite>,
    pub w2_10pct: Vec<CommitWrite>,
    pub w2_branch: Vec<CommitWrite>,
    /// pairs: a feature commit (written untimed) then the merge commit (timed)
    pub w2_merge: Vec<(CommitWrite, CommitWrite)>,
    pub d2: Vec<CommitWrite>,
    /// per concurrency level k: k analyses, each a chain of commits on its own branch
    pub d3: Vec<(usize, Vec<Vec<CommitWrite>>)>,
    /// E3: small (median-sized) commits, each on its own branch forked from the main head of
    /// repository 0 after the history (`snap_hist`), for the CLI-shaped test.
    pub cli_small: Vec<CommitWrite>,
    /// E3: 1%-of-files commits on their own branches from the same fork point (named stress case).
    pub cli_stress: Vec<CommitWrite>,
    /// E3: two commits on `main` of repository 0 with the same parent (`snap_hist[0]`): the
    /// same-ref conflict, and the external commit an already-open reader must observe.
    pub cli_main_pair: Vec<CommitWrite>,
    /// E3: a chain of small commits on `main` of repository 0 from `snap_hist[0]` (crash test).
    pub crash_chain: Vec<CommitWrite>,
    pub snap_hist: Snapshot,
    pub snap_after_w2: Snapshot,
    pub params: QueryParams,
    pub unit_of_uv: HashMap<Id, Id>,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct QueryParams {
    pub categories: Vec<Id>,
    /// (kind, a, b): kind is "parent_child", "branch_heads" or "merge_parent"
    pub q2_pairs: Vec<(String, Snapshot, Snapshot)>,
    pub requirements: Vec<Id>,
    pub paths: Vec<String>,
    pub entities: Vec<Id>,
    pub run_pairs: Vec<(Id, Id)>,
    pub repos: Vec<Id>,
    pub blob_evidence: Vec<Id>,
}

// ---------------------------------------------------------------- internal content model

#[derive(Clone)]
pub(crate) struct Spec {
    pub(crate) subject: Id,
    pub(crate) pred: &'static str,
    pub(crate) object: Option<Id>,
    pub(crate) value: Option<String>,
    pub(crate) key: i64,
    pub(crate) status: Status,
    pub(crate) conf: f64,
    pub(crate) n_ev: u8,
    pub(crate) line: i32,
}

#[derive(Clone, Default)]
pub(crate) struct Content {
    pub(crate) specs: Vec<Spec>,
    /// (src spec, kind, dst spec) within the same version
    pub(crate) links: Vec<(u32, &'static str, u32)>,
}

struct FlowDef {
    unit_id: Id,
    path: String,
    inputs: Vec<usize>, // local file indices
    category: Id,
    host_key: String,
    slots: usize,
}

struct RepoState {
    repo_id: Id,
    file_units: Vec<Id>,
    file_paths: Vec<String>,
    file_service: Vec<usize>,
    flows: Vec<FlowDef>,
    flows_of_file: Vec<Vec<usize>>,
    /// functions per service (for mutation), terminal and mid functions per service
    svc_terminal: Vec<Vec<Id>>,
    svc_mid: Vec<Vec<Id>>,
    /// functions defined in each file
    file_functions: Vec<Vec<Id>>,
    branches: Vec<Branch>,
    commits_target: usize,
    commits_done: usize,
}

#[derive(Clone)]
struct Branch {
    name: String,
    kind: CommitKind,
    head: Id,
    files: Vec<Id>,
    flows: Vec<Id>,
    base_files: Vec<Id>,
    fp_depth: i64,
    checkpoint: Id,
    remaining: usize,
    unmerged: usize,
}

const ATTR_PREDS: [&str; 10] = [
    "language",
    "pii_level",
    "auth_required",
    "retention_days",
    "region",
    "encrypted",
    "owner_team",
    "lawful_basis",
    "sampling",
    "framework",
];
const EV_KINDS: [&str; 4] = ["code", "config", "runtime", "ai_rationale"];
const ROLES: [&str; 3] = ["supports", "violates", "context"];
const MODELS: [&str; 3] = ["model-a", "model-b", "model-c"];
pub const N_REQUIREMENTS: usize = 50;

pub(crate) fn denies(pred: &str) -> &'static str {
    match pred {
        "calls" => "denies:calls",
        "classifies" => "denies:classifies",
        "read_by" => "denies:read_by",
        "writes" => "denies:writes",
        "exposes" => "denies:exposes",
        "publishes" => "denies:publishes",
        "consumes" => "denies:consumes",
        "sends_to" => "denies:sends_to",
        _ => "denies:other",
    }
}

/// Requirement membership is a function of the claim key, so it is stable across versions.
pub fn requirement_of(key: i64) -> Option<(Id, &'static str)> {
    let h = mix64(key as u64 ^ 0xA5A5);
    if h % 1000 < 20 {
        Some((((h >> 10) % N_REQUIREMENTS as u64) as Id + 1, ROLES[((h >> 20) % 3) as usize]))
    } else {
        None
    }
}

pub struct Ids {
    pub entity: Id,
    pub unit: Id,
    pub commit: Id,
    pub uv: Id,
    pub claim: Id,
    pub evidence: Id,
    pub run: Id,
    pub llm: Id,
    pub blob: Id,
}
impl Ids {
    fn new() -> Self {
        Ids { entity: 0, unit: 0, commit: 0, uv: 0, claim: 0, evidence: 0, run: 0, llm: 0, blob: 0 }
    }
}
fn next(x: &mut Id) -> Id {
    *x += 1;
    *x
}

/// Shared helpers that turn content into rows; also used by the real-data loader.
pub struct Builder {
    pub rng: Rng,
    pub ids: Ids,
    pub clock: i64,
    pub(crate) uv_content: HashMap<Id, Rc<Content>>,
    uv_claims: HashMap<Id, Rc<Vec<Id>>>,
    pub(crate) flow_versions: HashMap<(Id, i64), Id>,
    pub unit_of_uv: HashMap<Id, Id>,
}

impl Builder {
    pub fn new(seed: u64) -> Self {
        Builder {
            rng: Rng::new(seed),
            ids: Ids::new(),
            clock: 1_700_000_000,
            uv_content: HashMap::new(),
            uv_claims: HashMap::new(),
            flow_versions: HashMap::new(),
            unit_of_uv: HashMap::new(),
        }
    }

    pub(crate) fn start_commit(&mut self, repo_id: Id, kind: CommitKind, parents: &[Id], fp_depth: i64, parent_cp: Id) -> CommitWrite {
        let cid = next(&mut self.ids.commit);
        self.clock += 600;
        let run_id = next(&mut self.ids.run);
        let mut llm = Vec::new();
        for _ in 0..self.rng.range(3, 20) {
            let ti = self.rng.range(500, 20_000) as i64;
            let to = self.rng.range(100, 4_000) as i64;
            llm.push(LlmCall {
                id: next(&mut self.ids.llm),
                run_id,
                model: *self.rng.pick(&MODELS),
                tokens_in: ti,
                tokens_out: to,
                cost: ti * 3 + to * 15,
                ms: self.rng.range(200, 30_000) as i64,
            });
        }
        let mut blobs = Vec::new();
        for _ in 0..self.rng.range(1, 2) {
            // log-uniform 1 KB .. 64 KB
            let size = (1024.0 * (64f64).powf(self.rng.f64())) as usize;
            blobs.push(Blob { id: next(&mut self.ids.blob), size, seed: self.rng.next_u64() });
        }
        let checkpoint = if fp_depth % CHECKPOINT_EVERY == 0 { cid } else { parent_cp };
        CommitWrite {
            kind,
            ref_name: "main".into(),
            commit: Commit { id: cid, repo_id, sha: format!("{:040x}", mix64(cid as u64) as u128 * 0x1_0000_0001) },
            parents: parents
                .iter()
                .enumerate()
                .map(|(i, p)| CommitParent { commit_id: cid, parent_id: *p, ord: i as i32 })
                .collect(),
            run: Run {
                id: run_id,
                repo_id,
                commit_id: cid,
                started_at: self.clock,
                tool_versions: "{\"analyzer\":\"0.1.0\",\"rules\":\"2026.12\"}".into(),
            },
            llm_calls: llm,
            blobs,
            unit_versions: vec![],
            claims: vec![],
            evidence: vec![],
            links: vec![],
            req_claims: vec![],
            status_hist: vec![],
            manifest: vec![],
            delta: vec![],
            fp_depth,
            checkpoint_id: checkpoint,
            changed_files: 0,
        }
    }

    /// Materialise one unit version: rows for the version, its claims, evidence, links.
    pub(crate) fn emit_version(
        &mut self,
        cw: &mut CommitWrite,
        unit_id: Id,
        content: Rc<Content>,
        ev_paths: &[String],
        extra_links: &[(u32, &'static str, Id)],
        content_hash: i64,
    ) -> Id {
        let uv = next(&mut self.ids.uv);
        self.unit_of_uv.insert(uv, unit_id);
        cw.unit_versions.push(UnitVersion { id: uv, unit_id, content_hash });
        let mut claim_ids = Vec::with_capacity(content.specs.len());
        let run_id = cw.run.id;
        let blob_ids: Vec<Id> = cw.blobs.iter().map(|b| b.id).collect();
        for (i, s) in content.specs.iter().enumerate() {
            let cid = next(&mut self.ids.claim);
            claim_ids.push(cid);
            cw.claims.push(Claim {
                id: cid,
                key: s.key,
                unit_version_id: Some(uv),
                run_id,
                subject_id: s.subject,
                predicate: s.pred.to_string(),
                object_id: s.object,
                value: s.value.clone(),
                status: s.status,
                confidence: s.conf,
            });
            for e in 0..s.n_ev {
                let h = mix64((s.key as u64) ^ (e as u64) ^ (content_hash as u64));
                let blob_id = if !blob_ids.is_empty() && h % 10 == 0 { Some(blob_ids[(h >> 8) as usize % blob_ids.len()]) } else { None };
                let ls = s.line + e as i32 * 3;
                cw.evidence.push(Evidence {
                    id: next(&mut self.ids.evidence),
                    claim_id: cid,
                    kind: EV_KINDS[(h >> 4) as usize % 4],
                    path: ev_paths[(i + e as usize) % ev_paths.len()].clone(),
                    line_start: ls,
                    line_end: ls + 2,
                    blob_id,
                });
            }
            if let Some((req, role)) = requirement_of(s.key) {
                cw.req_claims.push(RequirementClaim { requirement_id: req, claim_id: cid, role });
            }
            if s.status == Status::Retracted {
                cw.status_hist.push(StatusHist {
                    claim_id: cid,
                    at: self.clock,
                    old_status: Status::Inferred,
                    new_status: Status::Retracted,
                    actor: "analyst".into(),
                });
            }
        }
        for (a, k, b) in &content.links {
            cw.links.push(ClaimLink { src_claim_id: claim_ids[*a as usize], kind: k, dst_claim_id: claim_ids[*b as usize] });
        }
        for (a, k, old) in extra_links {
            cw.links.push(ClaimLink { src_claim_id: claim_ids[*a as usize], kind: k, dst_claim_id: *old });
        }
        self.uv_content.insert(uv, content);
        self.uv_claims.insert(uv, Rc::new(claim_ids));
        uv
    }

    pub(crate) fn finish_commit(&mut self, cw: &mut CommitWrite, units: &[(Id, Id)], parent_units: Option<&[(Id, Id)]>) {
        cw.manifest = units.to_vec();
        if let Some(p) = parent_units {
            let pm: HashMap<Id, Id> = p.iter().cloned().collect();
            let cm: HashMap<Id, Id> = units.iter().cloned().collect();
            for (u, v) in units {
                if pm.get(u) != Some(v) {
                    cw.delta.push((*u, Some(*v)));
                }
            }
            for (u, _) in p {
                if !cm.contains_key(u) {
                    cw.delta.push((*u, None));
                }
            }
            cw.delta.sort();
        }
    }
}

fn status_initial(rng: &mut Rng, retractable: bool) -> Status {
    let x = rng.f64();
    if retractable && x < 0.05 {
        Status::Retracted
    } else if x < 0.20 {
        Status::Verified
    } else if x < 0.50 {
        Status::Inferred
    } else {
        Status::Observed
    }
}

pub(crate) fn spec(rng: &mut Rng, subject: Id, pred: &'static str, object: Option<Id>, value: Option<String>, retractable: bool) -> Spec {
    let key = claim_key(subject, pred, object, value.as_deref());
    let n_ev = match rng.below(10) {
        0..=3 => 1,
        4..=6 => 2,
        7..=8 => 3,
        _ => 4,
    };
    Spec {
        subject,
        pred,
        object,
        value,
        key,
        status: status_initial(rng, retractable),
        conf: (500 + rng.below(500)) as f64 / 1000.0,
        n_ev,
        line: rng.range(1, 2000) as i32,
    }
}

/// Heavy-tailed files-changed count: log-normal with median 2 and p95 about 30, plus rare
/// bulk commits of 1k to 4k files (about 1 in 1,000).
fn files_changed(rng: &mut Rng, n_files: usize) -> usize {
    if rng.chance(0.001) {
        return rng.range(1000, 4000).min(n_files);
    }
    // Box-Muller
    let u1 = rng.f64().max(1e-12);
    let u2 = rng.f64();
    let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
    let x = (0.693 + 1.65 * z).exp().round() as usize;
    x.clamp(1, n_files)
}

// ---------------------------------------------------------------- generator

/// Sizes of the generated write pools. `Default` reproduces the original benchmark's pools;
/// E3 asks for long D2/D3 chains and the CLI and crash payloads.
#[derive(Clone, Debug)]
pub struct GenOpts {
    pub d2_commits: usize,
    pub d3_chain: usize,
    pub d3_ks: Vec<usize>,
    pub cli_small: usize,
    pub cli_stress: usize,
    pub crash_chain: usize,
}
impl Default for GenOpts {
    fn default() -> Self {
        GenOpts { d2_commits: 150, d3_chain: 6, d3_ks: vec![1, 2, 4, 8], cli_small: 0, cli_stress: 0, crash_chain: 0 }
    }
}

pub fn generate(size: &str, seed: u64) -> Dataset {
    generate_with(size, seed, &GenOpts::default())
}

pub fn generate_with(size: &str, seed: u64, go: &GenOpts) -> Dataset {
    let p = SizeParams::for_size(size);
    let mut b = Builder::new(seed);
    let mut base = BaseRows::default();
    for r in 0..N_REQUIREMENTS {
        base.requirements.push(Requirement { id: r as Id + 1, key: format!("gdpr:art-{}", r + 1) });
    }
    let mut repos: Vec<RepoState> = Vec::new();
    // initial content per file, per repo
    let mut initial_content: Vec<Vec<Content>> = Vec::new();
    let svc_per_repo = (p.services / p.repos).max(1);
    let files_per_svc = (p.files / p.services).max(1);
    let ents_per_svc = (p.entities / p.services).max(10);
    let rel_per_svc = p.rel_claims / p.services;
    let attr_per_svc = p.attr_claims / p.services;
    let flows_per_repo = p.flows / p.repos;
    // queues of every service, to wire consumers across services and repos afterwards
    let mut all_queues: Vec<(usize, usize, Id)> = Vec::new(); // (repo, svc, queue)
    let mut spine_heads: Vec<Vec<Vec<Id>>> = Vec::new(); // repo -> svc -> first 30% spine
    let mut fn_file: HashMap<Id, (usize, usize)> = HashMap::new(); // fn -> (repo, local file)
    let mut cats_of_repo: Vec<Vec<Id>> = Vec::new();
    let mut hosts_of_repo: Vec<Vec<(Id, String)>> = Vec::new();

    for r in 0..p.repos {
        let repo_id = r as Id + 1;
        base.repos.push(Repo { id: repo_id, name: format!("repo-{r}") });
        let mut rng = b.rng.fork(r as u64);
        let ent = |base: &mut BaseRows, ids: &mut Ids, kind: &str, key: String| -> Id {
            let id = next(&mut ids.entity);
            base.entities.push(Entity { id, repo_id, kind: kind.to_string(), key });
            id
        };
        let cats: Vec<Id> = (0..p.categories_per_repo).map(|i| ent(&mut base, &mut b.ids, KIND_CATEGORY, format!("r{r}/cat/{i}"))).collect();
        let n_hosts = (ents_per_svc * svc_per_repo / 200).max(5);
        let hosts: Vec<(Id, String)> = (0..n_hosts)
            .map(|i| {
                let k = format!("r{r}/host/h{i}.example.net");
                (ent(&mut base, &mut b.ids, KIND_HOST, k.clone()), k)
            })
            .collect();
        let envs: Vec<Id> = (0..3).map(|i| ent(&mut base, &mut b.ids, "environment", format!("r{r}/env/{i}"))).collect();
        let mut st = RepoState {
            repo_id,
            file_units: vec![],
            file_paths: vec![],
            file_service: vec![],
            flows: vec![],
            flows_of_file: vec![],
            svc_terminal: vec![],
            svc_mid: vec![],
            file_functions: vec![],
            branches: vec![],
            commits_target: 0,
            commits_done: 0,
        };
        let mut contents: Vec<Content> = Vec::new();
        let mut heads_r = Vec::new();
        for s in 0..svc_per_repo {
            let langs = ["ts", "py", "go", "java"];
            let lang_a = langs[rng.below(4)];
            let lang_b = langs[rng.below(4)];
            let f0 = st.file_units.len();
            for i in 0..files_per_svc {
                let uid = next(&mut b.ids.unit);
                let ext = if i % 3 == 0 { lang_b } else { lang_a };
                let path = format!("r{r}/svc{s}/src/m{}/f{i}.{ext}", i / 20);
                base.units.push(Unit { id: uid, repo_id, kind: UnitKind::File, path: path.clone() });
                st.file_units.push(uid);
                st.file_paths.push(path);
                st.file_service.push(s);
                st.file_functions.push(vec![]);
                st.flows_of_file.push(vec![]);
                contents.push(Content::default());
            }
            let nf = files_per_svc;
            let file_of = |rng: &mut Rng| f0 + rng.below(nf);
            let svc = ent(&mut base, &mut b.ids, "service", format!("r{r}/svc{s}"));
            let n = ents_per_svc;
            let n_fields = n / 10;
            let n_ds = (n / 100).max(1);
            let n_ep = n / 20;
            let n_q = (n / 100).max(1);
            let deps: Vec<Id> = (0..2).map(|i| ent(&mut base, &mut b.ids, "deployment", format!("r{r}/svc{s}/dep{i}"))).collect();
            let n_fn = n.saturating_sub(n_fields + n_ds + n_ep + n_q + 3).max(8);
            let fields: Vec<(Id, usize)> = (0..n_fields).map(|i| (ent(&mut base, &mut b.ids, "field", format!("r{r}/svc{s}/field/{i}")), file_of(&mut rng))).collect();
            let dss: Vec<Id> = (0..n_ds).map(|i| ent(&mut base, &mut b.ids, "datastore", format!("r{r}/svc{s}/ds/{i}"))).collect();
            let eps: Vec<Id> = (0..n_ep).map(|i| ent(&mut base, &mut b.ids, "endpoint", format!("r{r}/svc{s}/ep/{i}"))).collect();
            let qs: Vec<Id> = (0..n_q).map(|i| ent(&mut base, &mut b.ids, "queue", format!("r{r}/svc{s}/q/{i}"))).collect();
            let mut fns: Vec<(Id, usize)> = Vec::new();
            for i in 0..n_fn {
                let id = ent(&mut base, &mut b.ids, "function", format!("r{r}/svc{s}/fn/{i}"));
                let f = file_of(&mut rng);
                st.file_functions[f].push(id);
                fn_file.insert(id, (r, f));
                fns.push((id, f));
            }
            let n_spine = n_fn / 4;
            let n_mid = n_fn / 4;
            let spine = &fns[..n_spine];
            let mid = &fns[n_spine..n_spine + n_mid];
            let term = &fns[n_spine + n_mid..];
            st.svc_terminal.push(term.iter().map(|x| x.0).collect());
            st.svc_mid.push(mid.iter().map(|x| x.0).collect());
            let mut rel = 0usize;
            let mut seen: HashSet<i64> = HashSet::new();
            let mut add = |_rng: &mut Rng, contents: &mut Vec<Content>, file: usize, s: Spec, rel: &mut usize| {
                if seen.insert(s.key) {
                    contents[file].specs.push(s);
                    *rel += 1;
                }
            };
            // category -> field (owned by the field's file)
            for (fid, f) in &fields {
                let c = *rng.pick(&cats);
                let sp = spec(&mut rng, c, "classifies", Some(*fid), None, true);
                add(&mut rng, &mut contents, *f, sp, &mut rel);
                if rng.chance(0.3) {
                    let c2 = *rng.pick(&cats);
                    let sp = spec(&mut rng, c2, "classifies", Some(*fid), None, true);
                    add(&mut rng, &mut contents, *f, sp, &mut rel);
                }
                // field -> spine function in the first 40%
                let reads = 1 + usize::from(rng.chance(0.3));
                for _ in 0..reads {
                    let (g, gf) = spine[rng.below((n_spine * 3 / 5).max(1))];
                    let sp = spec(&mut rng, *fid, "read_by", Some(g), None, true);
                    add(&mut rng, &mut contents, gf, sp, &mut rel);
                }
            }
            // spine structure
            for i in 0..n_spine {
                let (f, ff) = spine[i];
                for _ in 0..rng.count(p.spine_out) {
                    let j = if rng.chance(p.p_back) && i > 0 {
                        i - 1 - rng.below(i.min(p.window))
                    } else if i + 1 < n_spine {
                        i + 1 + rng.below((n_spine - i - 1).min(p.window))
                    } else {
                        continue;
                    };
                    let sp = spec(&mut rng, f, "calls", Some(spine[j].0), None, true);
                    add(&mut rng, &mut contents, ff, sp, &mut rel);
                }
                for _ in 0..rng.count(1.0) {
                    let m = mid[rng.below(mid.len())].0;
                    let sp = spec(&mut rng, f, "calls", Some(m), None, true);
                    add(&mut rng, &mut contents, ff, sp, &mut rel);
                }
                if rng.chance(0.08) {
                    let d = *rng.pick(&dss);
                    let sp = spec(&mut rng, f, "writes", Some(d), None, true);
                    add(&mut rng, &mut contents, ff, sp, &mut rel);
                }
                if i >= n_spine / 2 && rng.chance(0.05) {
                    let q = *rng.pick(&qs);
                    let sp = spec(&mut rng, f, "publishes", Some(q), None, true);
                    add(&mut rng, &mut contents, ff, sp, &mut rel);
                }
                if i >= n_spine / 5 && rng.chance(p.p_host) {
                    let h = rng.pick(&hosts).0;
                    let sp = spec(&mut rng, f, "sends_to", Some(h), None, true);
                    add(&mut rng, &mut contents, ff, sp, &mut rel);
                }
            }
            for d in &dss {
                for _ in 0..2 {
                    let (g, gf) = spine[rng.below(n_spine)];
                    let sp = spec(&mut rng, *d, "read_by", Some(g), None, true);
                    add(&mut rng, &mut contents, gf, sp, &mut rel);
                }
            }
            for e in &eps {
                let (g, gf) = if rng.chance(0.5) { spine[n_spine / 2 + rng.below(n_spine - n_spine / 2)] } else { mid[rng.below(mid.len())] };
                let sp = spec(&mut rng, g, "exposes", Some(*e), None, true);
                add(&mut rng, &mut contents, gf, sp, &mut rel);
            }
            for q in &qs {
                // every queue has at least one publisher
                let (g, gf) = spine[n_spine / 2 + rng.below(n_spine - n_spine / 2)];
                let sp = spec(&mut rng, g, "publishes", Some(*q), None, true);
                add(&mut rng, &mut contents, gf, sp, &mut rel);
                all_queues.push((r, s, *q));
            }
            // deployment facts, owned by the service's first file
            for d in &deps {
                let sp = spec(&mut rng, svc, "deployed_as", Some(*d), None, false);
                add(&mut rng, &mut contents, f0, sp, &mut rel);
                let env = *rng.pick(&envs);
                let sp = spec(&mut rng, *d, "targets", Some(env), None, false);
                add(&mut rng, &mut contents, f0, sp, &mut rel);
            }
            let sp = spec(&mut rng, svc, "deployed_in", Some(envs[0]), None, false);
            add(&mut rng, &mut contents, f0, sp, &mut rel);
            // padding: calls into dead-end functions until the relation budget is reached
            let callers: Vec<(Id, usize)> = spine.iter().chain(mid.iter()).cloned().collect();
            let mut guard = 0;
            while rel < rel_per_svc && guard < rel_per_svc * 4 {
                guard += 1;
                let (f, ff) = callers[rng.below(callers.len())];
                let t = term[rng.below(term.len())].0;
                let sp = spec(&mut rng, f, "calls", Some(t), None, true);
                add(&mut rng, &mut contents, ff, sp, &mut rel);
            }
            // attribute claims
            let subjects: Vec<(Id, usize)> = fns
                .iter()
                .cloned()
                .chain(fields.iter().cloned())
                .chain(eps.iter().map(|e| (*e, file_of(&mut rng))))
                .collect();
            let mut na = 0;
            let mut guard = 0;
            while na < attr_per_svc && guard < attr_per_svc * 4 {
                guard += 1;
                let (sub, f) = subjects[rng.below(subjects.len())];
                let pred = ATTR_PREDS[rng.below(ATTR_PREDS.len())];
                let value = if pred == "language" { if f % 3 == 0 { lang_b } else { lang_a }.to_string() } else { format!("v{}", rng.below(20)) };
                let sp = spec(&mut rng, sub, pred, None, Some(value), true);
                let before = contents[f].specs.len();
                add(&mut rng, &mut contents, f, sp, &mut na);
                let _ = before;
            }
            heads_r.push(spine[..(n_spine * 3 / 10).max(1)].iter().map(|x| x.0).collect::<Vec<_>>());
        }
        spine_heads.push(heads_r);
        cats_of_repo.push(cats);
        hosts_of_repo.push(hosts);
        initial_content.push(contents);
        repos.push(st);
    }
    // queue consumers: a spine head of another service, sometimes another repository
    {
        let mut rng = b.rng.fork(777);
        for (r, s, q) in all_queues.clone() {
            for _ in 0..rng.range(1, 2) {
                let r2 = if p.repos > 1 && rng.chance(0.2) { rng.below(p.repos) } else { r };
                let nsvc = spine_heads[r2].len();
                let mut s2 = rng.below(nsvc);
                if nsvc > 1 && r2 == r && s2 == s {
                    s2 = (s2 + 1) % nsvc;
                }
                let g = *rng.pick(&spine_heads[r2][s2]);
                let (gr, gf) = fn_file[&g];
                let sp = spec(&mut rng, q, "consumes", Some(g), None, true);
                if !initial_content[gr][gf].specs.iter().any(|x| x.key == sp.key) {
                    initial_content[gr][gf].specs.push(sp);
                }
            }
        }
    }
    // contradictions (2% of relation claims) and verified_by links (1%)
    {
        let mut rng = b.rng.fork(778);
        for files in initial_content.iter_mut() {
            for c in files.iter_mut() {
                let n = c.specs.len();
                for i in 0..n {
                    if c.specs[i].object.is_some() {
                        if rng.chance(0.02) {
                            let o = c.specs[i].clone();
                            let mut sp = spec(&mut rng, o.subject, denies(o.pred), None, Some(format!("{}", o.object.unwrap())), false);
                            sp.status = Status::Disputed;
                            c.specs.push(sp);
                            c.links.push(((c.specs.len() - 1) as u32, "contradicts", i as u32));
                        } else if rng.chance(0.01) && n > 1 {
                            let j = rng.below(n);
                            if j != i {
                                c.links.push((i as u32, "verified_by", j as u32));
                            }
                        }
                    }
                }
            }
        }
    }
    // flows
    for (r, st) in repos.iter_mut().enumerate() {
        let mut rng = b.rng.fork(1000 + r as u64);
        let nsvc = st.svc_terminal.len();
        for i in 0..flows_per_repo {
            let uid = next(&mut b.ids.unit);
            let s = rng.below(nsvc);
            let svc_files: Vec<usize> = (0..st.file_units.len()).filter(|f| st.file_service[*f] == s).collect();
            let mut inputs: Vec<usize> = (0..rng.range(2, 5)).map(|_| *rng.pick(&svc_files)).collect();
            if rng.chance(0.2) {
                inputs.push(rng.below(st.file_units.len()));
            }
            inputs.sort();
            inputs.dedup();
            let path = format!("r{r}/flows/svc{s}/flow{i}");
            base.units.push(Unit { id: uid, repo_id: st.repo_id, kind: UnitKind::Flow, path: path.clone() });
            for f in &inputs {
                st.flows_of_file[*f].push(st.flows.len());
            }
            let (_, hk) = rng.pick(&hosts_of_repo[r]).clone();
            st.flows.push(FlowDef { unit_id: uid, path, inputs, category: *rng.pick(&cats_of_repo[r]), host_key: hk, slots: rng.range(3, 5) });
        }
    }

    let mut ds = Dataset {
        name: p.name.to_string(),
        seed,
        synthetic_notes: vec![],
        initial: InitialLoad { base, commits: vec![], eval: vec![] },
        history: vec![],
        w2_1pct: vec![],
        w2_10pct: vec![],
        w2_branch: vec![],
        w2_merge: vec![],
        d2: vec![],
        d3: vec![],
        cli_small: vec![],
        cli_stress: vec![],
        cli_main_pair: vec![],
        crash_chain: vec![],
        snap_hist: vec![],
        snap_after_w2: vec![],
        params: QueryParams::default(),
        unit_of_uv: HashMap::new(),
    };

    // root commits
    let mut g = Gen { b, repos };
    for r in 0..g.repos.len() {
        let repo_id = g.repos[r].repo_id;
        let mut cw = g.b.start_commit(repo_id, CommitKind::Root, &[], 0, 0);
        let mut files = Vec::new();
        let contents = std::mem::take(&mut initial_content[r]);
        for (f, c) in contents.into_iter().enumerate() {
            let h = g.b.rng.next_u64() as i64;
            let path = vec![g.repos[r].file_paths[f].clone()];
            let uv = g.b.emit_version(&mut cw, g.repos[r].file_units[f], Rc::new(c), &path, &[], h);
            files.push(uv);
        }
        let flows = (0..g.repos[r].flows.len()).map(|fl| g.flow_version(&mut cw, r, fl, &files)).collect::<Vec<_>>();
        let units = g.units_of(r, &files, &flows);
        g.b.finish_commit(&mut cw, &units, None);
        cw.changed_files = files.len();
        let head = cw.commit.id;
        let br = Branch { name: "main".into(), kind: CommitKind::Main, head, files: files.clone(), flows: flows.clone(), base_files: files.clone(), fp_depth: 0, checkpoint: head, remaining: 0, unmerged: 0 };
        g.repos[r].branches.push(br.clone());
        for k in 0..2 {
            let mut lb = br.clone();
            lb.name = format!("long{k}");
            lb.kind = CommitKind::Branch;
            g.repos[r].branches.push(lb);
        }
        g.repos[r].commits_target = p.commits / g.repos.len();
        ds.initial.commits.push(cw);
    }
    // evaluation re-runs at the root commit (Q7)
    for r in 0..g.repos.len() {
        let root = &ds.initial.commits[r];
        let mut cw = g.b.start_commit(root.commit.repo_id, CommitKind::Root, &[], 1, 0);
        g.b.ids.commit -= 1; // the eval run does not create a commit
        cw.run.commit_id = root.commit.id;
        cw.commit.id = root.commit.id;
        let mut rng = g.b.rng.fork(5000 + r as u64);
        for c in &root.claims {
            let x = rng.f64();
            if x < 0.01 {
                continue; // missing in the re-run
            }
            let mut c2 = c.clone();
            c2.id = next(&mut g.b.ids.claim);
            c2.unit_version_id = None;
            c2.run_id = cw.run.id;
            if x < 0.02 {
                c2.status = if c.status == Status::Verified { Status::Inferred } else { Status::Verified };
            }
            cw.claims.push(c2);
            if x > 0.99 {
                let v = format!("rerun-{}", c.id);
                cw.claims.push(Claim {
                    id: next(&mut g.b.ids.claim),
                    key: claim_key(c.subject_id, "note", None, Some(&v)),
                    unit_version_id: None,
                    run_id: cw.run.id,
                    subject_id: c.subject_id,
                    predicate: "note".into(),
                    object_id: None,
                    value: Some(v),
                    status: Status::Inferred,
                    confidence: 0.5,
                });
            }
        }
        ds.params.run_pairs.push((root.run.id, cw.run.id));
        ds.initial.eval.push(cw);
    }

    // history
    let mut pc_pairs: Vec<(usize, Id, Id)> = vec![];
    let mut merges: Vec<(usize, Id, Id, Id)> = vec![];
    let mut hrng = g.b.rng.fork(9000);
    loop {
        let remaining: Vec<usize> = g.repos.iter().map(|r| r.commits_target - r.commits_done.min(r.commits_target)).collect();
        let total: usize = remaining.iter().sum();
        if total == 0 {
            break;
        }
        let mut x = hrng.below(total);
        let mut r = 0;
        while x >= remaining[r] {
            x -= remaining[r];
            r += 1;
        }
        let nfiles = g.repos[r].file_units.len();
        // a finished feature is merged first
        if let Some(fi) = g.repos[r].branches.iter().position(|b| b.kind == CommitKind::Feature && b.remaining == 0) {
            let cw = g.merge(r, 0, fi);
            merges.push((r, cw.commit.id, cw.parents[0].parent_id, cw.parents[1].parent_id));
            g.repos[r].branches.remove(fi);
            g.repos[r].commits_done += 1;
            ds.history.push(cw);
            continue;
        }
        let roll = hrng.f64();
        let n_active = g.repos[r].branches.iter().filter(|b| b.kind == CommitKind::Feature).count();
        let cw = if roll < 0.025 && n_active < 3 {
            let mut fb = g.repos[r].branches[0].clone();
            fb.name = format!("feat{}", g.b.ids.commit);
            fb.kind = CommitKind::Feature;
            fb.base_files = fb.files.clone();
            fb.remaining = hrng.range(1, 10);
            g.repos[r].branches.push(fb);
            let bi = g.repos[r].branches.len() - 1;
            let n = files_changed(&mut hrng, nfiles);
            g.commit(r, bi, n, CommitKind::Feature)
        } else if roll < 0.135 && n_active > 0 {
            let feats: Vec<usize> = (0..g.repos[r].branches.len()).filter(|i| g.repos[r].branches[*i].kind == CommitKind::Feature).collect();
            let bi = *hrng.pick(&feats);
            let n = files_changed(&mut hrng, nfiles);
            g.commit(r, bi, n, CommitKind::Feature)
        } else if roll < 0.285 {
            let bi = 1 + hrng.below(2);
            let n = files_changed(&mut hrng, nfiles);
            g.commit(r, bi, n, CommitKind::Branch)
        } else if roll < 0.29 && g.repos[r].branches[1].unmerged > 0 {
            let cw = g.merge(r, 0, 1);
            merges.push((r, cw.commit.id, cw.parents[0].parent_id, cw.parents[1].parent_id));
            cw
        } else {
            let n = files_changed(&mut hrng, nfiles);
            g.commit(r, 0, n, CommitKind::Main)
        };
        if cw.kind != CommitKind::Merge {
            pc_pairs.push((r, cw.parents[0].parent_id, cw.commit.id));
        }
        g.repos[r].commits_done += 1;
        ds.history.push(cw);
    }
    // make sure every repository has at least one merge for the q2 merge cases
    for r in 0..g.repos.len() {
        if !merges.iter().any(|m| m.0 == r) {
            let n = files_changed(&mut hrng, g.repos[r].file_units.len());
            let cw = g.commit(r, 1, n, CommitKind::Branch);
            ds.history.push(cw);
            let cw = g.merge(r, 0, 1);
            merges.push((r, cw.commit.id, cw.parents[0].parent_id, cw.parents[1].parent_id));
            ds.history.push(cw);
        }
    }
    ds.snap_hist = g.main_snapshot();
    let hist_main0 = g.repos[0].branches[0].clone();
    let hist_median_files = {
        let mut f: Vec<usize> = ds.history.iter().filter(|c| c.kind != CommitKind::Merge).map(|c| c.changed_files).collect();
        f.sort();
        f.get(f.len() / 2).cloned().unwrap_or(1).max(1)
    };

    // query parameters
    let mut qr = g.b.rng.fork(424242);
    let snap_with = |snap: &Snapshot, repo: usize, c: Id| -> Snapshot {
        let mut s = snap.clone();
        s[repo] = c;
        s
    };
    for _ in 0..4.min(pc_pairs.len()) {
        let (r, a, c) = pc_pairs[qr.below(pc_pairs.len())];
        ds.params.q2_pairs.push(("parent_child".into(), snap_with(&ds.snap_hist, r, a), snap_with(&ds.snap_hist, r, c)));
    }
    let r0 = &g.repos[0];
    ds.params.q2_pairs.push(("branch_heads".into(), snap_with(&ds.snap_hist, 0, r0.branches[0].head), snap_with(&ds.snap_hist, 0, r0.branches[1].head)));
    ds.params.q2_pairs.push(("branch_heads".into(), snap_with(&ds.snap_hist, 0, r0.branches[1].head), snap_with(&ds.snap_hist, 0, r0.branches[2].head)));
    let mut ms = merges.clone();
    // prefer the merges with the largest manifests difference: the latest ones
    ms.reverse();
    for (r, m, p1, p2) in ms.into_iter().take(3) {
        ds.params.q2_pairs.push(("merge_parent".into(), snap_with(&ds.snap_hist, r, m), snap_with(&ds.snap_hist, r, p1)));
        ds.params.q2_pairs.push(("merge_parent".into(), snap_with(&ds.snap_hist, r, m), snap_with(&ds.snap_hist, r, p2)));
    }
    let all_cats: Vec<Id> = cats_of_repo.iter().flatten().cloned().collect();
    for _ in 0..5 {
        ds.params.categories.push(*qr.pick(&all_cats));
    }
    ds.params.categories.sort();
    ds.params.categories.dedup();
    for _ in 0..10 {
        ds.params.requirements.push(qr.range(1, N_REQUIREMENTS) as Id);
    }
    for _ in 0..10 {
        let r = qr.below(g.repos.len());
        ds.params.paths.push(qr.pick(&g.repos[r].file_paths).clone());
    }
    let fns: Vec<Id> = ds.initial.base.entities.iter().filter(|e| e.kind == "function" || e.kind == "field").map(|e| e.id).collect();
    for _ in 0..10 {
        ds.params.entities.push(*qr.pick(&fns));
    }
    ds.params.repos = ds.initial.base.repos.iter().map(|r| r.id).collect();
    let ev_with_blob: Vec<Id> = ds.history.iter().flat_map(|c| c.evidence.iter().filter(|e| e.blob_id.is_some()).map(|e| e.id)).take(5000).collect();
    for _ in 0..10 {
        if !ev_with_blob.is_empty() {
            ds.params.blob_evidence.push(*qr.pick(&ev_with_blob));
        }
    }

    // write pools, all on repository 0
    let nf0 = g.repos[0].file_units.len();
    let one = (nf0 / 100).max(1);
    let ten = (nf0 / 10).max(1);
    for _ in 0..35 {
        let c = g.commit(0, 0, one, CommitKind::Main);
        ds.w2_1pct.push(c);
    }
    for _ in 0..35 {
        let c = g.commit(0, 0, ten, CommitKind::Main);
        ds.w2_10pct.push(c);
    }
    for _ in 0..35 {
        let c = g.commit(0, 1, one, CommitKind::Branch);
        ds.w2_branch.push(c);
    }
    for _ in 0..35 {
        let mut fb = g.repos[0].branches[0].clone();
        fb.name = format!("wfeat{}", g.b.ids.commit);
        fb.kind = CommitKind::Feature;
        fb.base_files = fb.files.clone();
        g.repos[0].branches.push(fb);
        let bi = g.repos[0].branches.len() - 1;
        let fc = g.commit(0, bi, one, CommitKind::Feature);
        let mc = g.merge(0, 0, bi);
        g.repos[0].branches.remove(bi);
        ds.w2_merge.push((fc, mc));
    }
    ds.snap_after_w2 = g.main_snapshot();
    let fork_state: Vec<Branch> = g.repos.iter().map(|r| r.branches[0].clone()).collect();
    for _ in 0..go.d2_commits {
        let c = g.commit(0, 0, one, CommitKind::Main);
        ds.d2.push(c);
    }
    for k in go.d3_ks.iter().cloned() {
        let mut analyses = Vec::new();
        for i in 0..k {
            let r = i % g.repos.len();
            let mut fb = fork_state[r].clone();
            fb.name = format!("d3-{k}-{i}");
            fb.kind = CommitKind::Feature;
            g.repos[r].branches.push(fb);
            let bi = g.repos[r].branches.len() - 1;
            let onr = (g.repos[r].file_units.len() / 100).max(1);
            let chain: Vec<CommitWrite> = (0..go.d3_chain).map(|_| g.commit(r, bi, onr, CommitKind::Feature)).collect();
            g.repos[r].branches.remove(bi);
            analyses.push(chain);
        }
        ds.d3.push((k, analyses));
    }
    // E3 payloads, generated last so that every earlier pool is identical to the original run's
    {
        let fork = |g: &mut Gen, name: String| -> usize {
            let mut fb = hist_main0.clone();
            fb.name = name;
            fb.kind = CommitKind::Feature;
            fb.base_files = fb.files.clone();
            g.repos[0].branches.push(fb);
            g.repos[0].branches.len() - 1
        };
        for i in 0..go.cli_small {
            let bi = fork(&mut g, format!("cli-small-{i}"));
            ds.cli_small.push(g.commit(0, bi, hist_median_files, CommitKind::Feature));
            g.repos[0].branches.remove(bi);
        }
        for i in 0..go.cli_stress {
            let bi = fork(&mut g, format!("cli-stress-{i}"));
            ds.cli_stress.push(g.commit(0, bi, one, CommitKind::Feature));
            g.repos[0].branches.remove(bi);
        }
        if go.cli_small > 0 {
            for _ in 0..2 {
                let bi = fork(&mut g, "main".into());
                g.repos[0].branches[bi].kind = CommitKind::Main;
                ds.cli_main_pair.push(g.commit(0, bi, hist_median_files, CommitKind::Main));
                g.repos[0].branches.remove(bi);
            }
        }
        if go.crash_chain > 0 {
            let bi = fork(&mut g, "main".into());
            g.repos[0].branches[bi].kind = CommitKind::Main;
            for _ in 0..go.crash_chain {
                ds.crash_chain.push(g.commit(0, bi, hist_median_files, CommitKind::Main));
            }
            g.repos[0].branches.remove(bi);
        }
    }
    ds.unit_of_uv = std::mem::take(&mut g.b.unit_of_uv);
    ds.synthetic_notes.push(format!("size params: {:?}", p));
    ds
}

struct Gen {
    b: Builder,
    repos: Vec<RepoState>,
}

impl Gen {
    fn main_snapshot(&self) -> Snapshot {
        self.repos.iter().map(|r| r.branches[0].head).collect()
    }

    fn units_of(&self, r: usize, files: &[Id], flows: &[Id]) -> Vec<(Id, Id)> {
        let st = &self.repos[r];
        let mut v: Vec<(Id, Id)> = st.file_units.iter().cloned().zip(files.iter().cloned()).collect();
        v.extend(st.flows.iter().map(|f| f.unit_id).zip(flows.iter().cloned()));
        v
    }

    /// Version of flow `fl` for the given file versions; reuses an existing version when the
    /// inputs are identical (content addressing).
    fn flow_version(&mut self, cw: &mut CommitWrite, r: usize, fl: usize, files: &[Id]) -> Id {
        let st = &self.repos[r];
        let f = &st.flows[fl];
        let mut h: u64 = 0x51_7cc1_b727_220a;
        for i in &f.inputs {
            h = mix64(h ^ files[*i] as u64);
        }
        let h = (h & i64::MAX as u64) as i64;
        if let Some(uv) = self.b.flow_versions.get(&(f.unit_id, h)) {
            return *uv;
        }
        let mut c = Content::default();
        for i in 0..f.slots {
            let hi = mix64(h as u64 ^ (i as u64 * 0x9E37));
            if i >= 2 && hi % 3 == 0 {
                continue;
            }
            let value = format!("{}#{}#{}", f.host_key, f.path, i);
            let key = claim_key(f.category, "flows_to", None, Some(&value));
            let status = match (hi >> 8) % 20 {
                0 => Status::Retracted,
                1..=6 => Status::Verified,
                7..=12 => Status::Inferred,
                _ => Status::Observed,
            };
            c.specs.push(Spec {
                subject: f.category,
                pred: "flows_to",
                object: None,
                value: Some(value),
                key,
                status,
                conf: ((hi >> 16) % 500 + 500) as f64 / 1000.0,
                n_ev: ((hi >> 24) % 4 + 1) as u8,
                line: ((hi >> 32) % 2000 + 1) as i32,
            });
        }
        let paths: Vec<String> = f.inputs.iter().map(|i| st.file_paths[*i].clone()).collect();
        let unit_id = f.unit_id;
        let uv = self.b.emit_version(cw, unit_id, Rc::new(c), &paths, &[], h);
        self.b.flow_versions.insert((unit_id, h), uv);
        uv
    }

    /// New version of a file derived from `from`: a few claims removed and added, one status flip.
    fn mutate_file(&mut self, cw: &mut CommitWrite, r: usize, f: usize, from: Id) -> Id {
        let old = self.b.uv_content[&from].clone();
        let old_ids = self.b.uv_claims[&from].clone();
        let mut c: Content = (*old).clone();
        let rng = &mut self.b.rng;
        let mut origin: Vec<Option<usize>> = (0..c.specs.len()).map(Some).collect();
        // remove one relation claim not involved in a link
        if rng.chance(0.6) && !c.specs.is_empty() {
            let i = rng.below(c.specs.len());
            let linked = c.links.iter().any(|(a, _, b)| *a as usize == i || *b as usize == i);
            if !linked {
                c.specs.remove(i);
                origin.remove(i);
                for l in c.links.iter_mut() {
                    if l.0 as usize > i {
                        l.0 -= 1
                    }
                    if l.2 as usize > i {
                        l.2 -= 1
                    }
                }
            }
        }
        // add up to two call edges from functions defined in this file
        let st = &self.repos[r];
        let fns = &st.file_functions[f];
        if !fns.is_empty() {
            let svc = st.file_service[f];
            for _ in 0..rng.range(0, 2) {
                let src = *rng.pick(fns);
                let dst = if rng.chance(0.8) { *rng.pick(&st.svc_terminal[svc]) } else { *rng.pick(&st.svc_mid[svc]) };
                let sp = spec(rng, src, "calls", Some(dst), None, true);
                if !c.specs.iter().any(|x| x.key == sp.key) {
                    c.specs.push(sp);
                    origin.push(None);
                }
            }
        }
        let mut extra = Vec::new();
        if rng.chance(0.5) && !c.specs.is_empty() {
            let i = rng.below(c.specs.len());
            let s = &mut c.specs[i];
            let newst = match s.status {
                Status::Observed => Status::Verified,
                Status::Inferred => Status::Verified,
                Status::Verified => Status::Disputed,
                Status::Disputed => Status::Retracted,
                Status::Retracted => Status::Inferred,
            };
            s.status = newst;
            if let Some(o) = origin[i] {
                extra.push((i as u32, "supersedes", old_ids[o]));
            }
        }
        for s in c.specs.iter_mut() {
            if rng.chance(0.2) {
                s.line += rng.range(1, 10) as i32;
            }
        }
        let h = rng.next_u64() as i64;
        let path = vec![st.file_paths[f].clone()];
        let unit = st.file_units[f];
        self.b.emit_version(cw, unit, Rc::new(c), &path, &extra, h)
    }

    fn recompute_flows(&mut self, cw: &mut CommitWrite, r: usize, files: &[Id], flows: &mut [Id], changed: &[usize]) {
        let mut todo: Vec<usize> = changed.iter().flat_map(|f| self.repos[r].flows_of_file[*f].iter().cloned()).collect();
        todo.sort();
        todo.dedup();
        for fl in todo {
            flows[fl] = self.flow_version(cw, r, fl, files);
        }
    }

    fn commit(&mut self, r: usize, bi: usize, n: usize, kind: CommitKind) -> CommitWrite {
        let br = self.repos[r].branches[bi].clone();
        let mut cw = self.b.start_commit(self.repos[r].repo_id, kind, &[br.head], br.fp_depth + 1, br.checkpoint);
        cw.ref_name = br.name.clone();
        let nfiles = self.repos[r].file_units.len();
        let mut chosen: Vec<usize> = if n * 2 >= nfiles {
            let mut all: Vec<usize> = (0..nfiles).collect();
            for i in (1..all.len()).rev() {
                let j = self.b.rng.below(i + 1);
                all.swap(i, j);
            }
            all.truncate(n);
            all
        } else {
            let mut set = HashSet::new();
            while set.len() < n {
                set.insert(self.b.rng.below(nfiles));
            }
            set.into_iter().collect()
        };
        chosen.sort();
        let mut files = br.files.clone();
        for f in &chosen {
            files[*f] = self.mutate_file(&mut cw, r, *f, br.files[*f]);
        }
        let mut flows = br.flows.clone();
        self.recompute_flows(&mut cw, r, &files, &mut flows, &chosen);
        let units = self.units_of(r, &files, &flows);
        let parent_units = self.units_of(r, &br.files, &br.flows);
        self.b.finish_commit(&mut cw, &units, Some(&parent_units));
        cw.changed_files = chosen.len();
        let b = &mut self.repos[r].branches[bi];
        b.head = cw.commit.id;
        b.files = files;
        b.flows = flows;
        b.fp_depth += 1;
        b.checkpoint = cw.checkpoint_id;
        b.remaining = b.remaining.saturating_sub(1);
        b.unmerged += 1;
        cw
    }

    /// Two-parent merge of branch `si` into branch `ti` (three-way on unit versions).
    fn merge(&mut self, r: usize, ti: usize, si: usize) -> CommitWrite {
        let t = self.repos[r].branches[ti].clone();
        let s = self.repos[r].branches[si].clone();
        let mut cw = self.b.start_commit(self.repos[r].repo_id, CommitKind::Merge, &[t.head, s.head], t.fp_depth + 1, t.checkpoint);
        cw.ref_name = t.name.clone();
        let mut files = t.files.clone();
        let mut changed = Vec::new();
        for f in 0..files.len() {
            let (tv, sv, bv) = (t.files[f], s.files[f], s.base_files[f]);
            if tv == sv || sv == bv {
                continue;
            }
            files[f] = if tv == bv { sv } else { self.mutate_file(&mut cw, r, f, tv) };
            changed.push(f);
        }
        let mut flows = t.flows.clone();
        self.recompute_flows(&mut cw, r, &files, &mut flows, &changed);
        let units = self.units_of(r, &files, &flows);
        let parent_units = self.units_of(r, &t.files, &t.flows);
        self.b.finish_commit(&mut cw, &units, Some(&parent_units));
        cw.changed_files = changed.len();
        let tb = &mut self.repos[r].branches[ti];
        tb.head = cw.commit.id;
        tb.files = files;
        tb.flows = flows;
        tb.fp_depth += 1;
        tb.checkpoint = cw.checkpoint_id;
        let sb = &mut self.repos[r].branches[si];
        sb.base_files = sb.files.clone();
        sb.unmerged = 0;
        cw
    }
}
