//! Loader for dataset R: `data/real/<repo>/{commits,nodes,edges}.jsonl` (DESIGN.md "Datasets").
//!
//! What is real: the node/edge graph (taken as the relation claims at every commit, owned by
//! the unit of the edge's `file`), the commit DAG, and the changed-file lists that drive which
//! unit versions change. What is synthetic: content changes (a changed file gets a new unit
//! version with the same claims), data categories and their `classifies` edges, which real
//! nodes count as external hosts, attribute claims, statuses, evidence, requirements, runs,
//! flow units and the write pools. The harness writes this list into the results.

use crate::gen::{spec, Builder, Content, Dataset, QueryParams, Spec};
use crate::model::*;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::BufRead;
use std::path::Path;
use std::rc::Rc;

#[derive(Deserialize)]
struct JCommit {
    sha: String,
    parents: Vec<String>,
    files: Vec<String>,
}
#[derive(Deserialize)]
struct JNode {
    id: String,
    kind: String,
    file: Option<String>,
}
#[derive(Deserialize)]
struct JEdge {
    src: String,
    dst: String,
    rel: String,
    file: Option<String>,
}

fn read_jsonl<T: for<'de> Deserialize<'de>>(p: &Path) -> Result<Vec<T>> {
    let f = std::fs::File::open(p).with_context(|| format!("open {p:?}"))?;
    let mut out = Vec::new();
    for (i, line) in std::io::BufReader::new(f).lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        out.push(serde_json::from_str(&line).with_context(|| format!("{p:?} line {}", i + 1))?);
    }
    Ok(out)
}

fn intern(s: &str, pool: &mut HashMap<String, &'static str>) -> &'static str {
    if let Some(x) = pool.get(s) {
        return x;
    }
    let l: &'static str = Box::leak(s.to_string().into_boxed_str());
    pool.insert(s.to_string(), l);
    l
}

/// Node kinds relabelled as external hosts (outside the trust boundary) for Q1 and Q5.
pub const HOST_KINDS: [&str; 2] = ["external_ref", "dependency"];
pub const CATEGORIES_PER_REPO: usize = 20;

struct RepoLoad {
    repo_id: Id,
    unit_of_file: HashMap<String, usize>,
    file_units: Vec<Id>,
    file_paths: Vec<String>,
    flows: Vec<(Id, String, Vec<usize>, Id, String)>, // unit, path, inputs, category, host key
    head: (Vec<Id>, Vec<Id>, Id, i64, Id),             // files, flows, commit, fp_depth, checkpoint
}

pub fn load(root: &Path, repos: &[String], seed: u64) -> Result<Dataset> {
    load_with(root, repos, seed, &crate::gen::GenOpts::default())
}

pub fn load_with(root: &Path, repos: &[String], seed: u64, go: &crate::gen::GenOpts) -> Result<Dataset> {
    let mut b = Builder::new(seed);
    let mut base = BaseRows::default();
    for r in 0..crate::gen::N_REQUIREMENTS {
        base.requirements.push(Requirement { id: r as Id + 1, key: format!("gdpr:art-{}", r + 1) });
    }
    let mut preds: HashMap<String, &'static str> = HashMap::new();
    let mut ds_init_commits = Vec::new();
    let mut ds_eval = Vec::new();
    let mut history: Vec<CommitWrite> = Vec::new();
    let mut params = QueryParams::default();
    let mut loads: Vec<RepoLoad> = Vec::new();
    let mut snap_hist = Vec::new();
    let mut notes = vec![
        "dataset R: node/edge graph, commit DAG and changed-file lists are real; content changes are simulated (same claims, new unit version) because the graph exists only for the last commit".to_string(),
        format!("data categories are synthetic ({CATEGORIES_PER_REPO} per repository), each with classifies edges to 10 random real nodes that have outgoing edges; real nodes of kind {:?} are labelled external_host", HOST_KINDS),
        "real edges are code structure (calls, imports, contains), not data flows; Q1/Q5 path counts therefore describe structural reachability".to_string(),
        "claims statuses, contradictions, evidence, requirements, runs, llm calls, blobs, flow units and write pools are synthetic".to_string(),
    ];
    let mut q2_pc = Vec::new();
    let mut q2_merge = Vec::new();
    let mut q2_branch = Vec::new();
    for (ri, name) in repos.iter().enumerate() {
        let dir = root.join("data").join("real").join(name);
        let commits: Vec<JCommit> = read_jsonl(&dir.join("commits.jsonl"))?;
        let nodes: Vec<JNode> = read_jsonl(&dir.join("nodes.jsonl"))?;
        let edges: Vec<JEdge> = read_jsonl(&dir.join("edges.jsonl"))?;
        if commits.is_empty() {
            bail!("{name}: no commits");
        }
        let repo_id = ri as Id + 1;
        base.repos.push(Repo { id: repo_id, name: name.clone() });
        let mut rng = b.rng.fork(ri as u64 + 31);
        // entities
        let mut ent: HashMap<String, Id> = HashMap::new();
        let mut ent_file: HashMap<Id, String> = HashMap::new();
        let mut hosts: Vec<(Id, String)> = Vec::new();
        let mut fn_nodes: Vec<Id> = Vec::new();
        // categories classify real nodes that have outgoing edges (any kind but the host kinds)
        let has_out: HashSet<&str> = edges.iter().map(|e| e.src.as_str()).collect();
        for n in &nodes {
            if ent.contains_key(&n.id) {
                continue;
            }
            let id = { b.ids.entity += 1; b.ids.entity };
            let kind = if HOST_KINDS.contains(&n.kind.as_str()) { KIND_HOST.to_string() } else { n.kind.clone() };
            if kind == KIND_HOST {
                hosts.push((id, n.id.clone()));
            }
            if kind != KIND_HOST && has_out.contains(n.id.as_str()) {
                fn_nodes.push(id);
            }
            base.entities.push(Entity { id, repo_id, kind, key: format!("{name}:{}", n.id) });
            ent.insert(n.id.clone(), id);
            if let Some(f) = &n.file {
                ent_file.insert(id, f.clone());
            }
        }
        let mut entity_of = |s: &str, base: &mut BaseRows, b: &mut Builder| -> Id {
            if let Some(x) = ent.get(s) {
                return *x;
            }
            b.ids.entity += 1;
            let id = b.ids.entity;
            base.entities.push(Entity { id, repo_id, kind: "unresolved".into(), key: format!("{name}:{s}") });
            ent.insert(s.to_string(), id);
            id
        };
        // units: every file that owns a node or an edge
        let mut files: BTreeMap<String, ()> = BTreeMap::new();
        for n in &nodes {
            if let Some(f) = &n.file {
                files.insert(f.clone(), ());
            }
        }
        for e in &edges {
            if let Some(f) = &e.file {
                files.insert(f.clone(), ());
            }
        }
        let mut rl = RepoLoad { repo_id, unit_of_file: HashMap::new(), file_units: vec![], file_paths: vec![], flows: vec![], head: (vec![], vec![], 0, 0, 0) };
        for f in files.keys() {
            b.ids.unit += 1;
            base.units.push(Unit { id: b.ids.unit, repo_id, kind: UnitKind::File, path: f.clone() });
            rl.unit_of_file.insert(f.clone(), rl.file_units.len());
            rl.file_units.push(b.ids.unit);
            rl.file_paths.push(f.clone());
        }
        let nf = rl.file_units.len();
        if nf == 0 {
            bail!("{name}: no files");
        }
        // content per file: real edges, a kind attribute per node, synthetic categories
        let mut contents: Vec<Content> = (0..nf).map(|_| Content::default()).collect();
        let mut seen: HashSet<i64> = HashSet::new();
        let mut put = |contents: &mut Vec<Content>, f: usize, s: Spec| {
            if seen.insert(s.key) {
                contents[f].specs.push(s);
            }
        };
        for e in &edges {
            let Some(f) = e.file.as_ref().and_then(|f| rl.unit_of_file.get(f)) else { continue };
            let src = entity_of(&e.src, &mut base, &mut b);
            let dst = entity_of(&e.dst, &mut base, &mut b);
            let p = intern(&e.rel, &mut preds);
            let s = spec(&mut rng, src, p, Some(dst), None, true);
            put(&mut contents, *f, s);
        }
        for n in &nodes {
            let Some(f) = n.file.as_ref().and_then(|f| rl.unit_of_file.get(f)) else { continue };
            let s = spec(&mut rng, ent[&n.id], "declared_kind", None, Some(n.kind.clone()), false);
            put(&mut contents, *f, s);
        }
        let mut cats = Vec::new();
        for i in 0..CATEGORIES_PER_REPO {
            b.ids.entity += 1;
            let c = b.ids.entity;
            base.entities.push(Entity { id: c, repo_id, kind: KIND_CATEGORY.into(), key: format!("{name}:cat/{i}") });
            cats.push(c);
            if fn_nodes.is_empty() {
                continue;
            }
            for _ in 0..10 {
                let t = *rng.pick(&fn_nodes);
                let f = ent_file.get(&t).and_then(|f| rl.unit_of_file.get(f)).cloned().unwrap_or(0);
                let s = spec(&mut rng, c, "classifies", Some(t), None, true);
                put(&mut contents, f, s);
            }
        }
        for c in contents.iter_mut() {
            let n = c.specs.len();
            for i in 0..n {
                if c.specs[i].object.is_some() && rng.chance(0.02) {
                    let o = c.specs[i].clone();
                    let mut s = spec(&mut rng, o.subject, crate::gen::denies(o.pred), None, Some(format!("{}", o.object.unwrap())), false);
                    s.status = Status::Disputed;
                    c.specs.push(s);
                    c.links.push(((c.specs.len() - 1) as u32, "contradicts", i as u32));
                }
            }
        }
        // synthetic flow units over real files
        let host_keys: Vec<String> = if hosts.is_empty() { vec!["none".into()] } else { hosts.iter().map(|h| h.1.clone()).collect() };
        for i in 0..(nf / 10).max(1) {
            b.ids.unit += 1;
            let mut inputs: Vec<usize> = (0..rng.range(2, 5)).map(|_| rng.below(nf)).collect();
            inputs.sort();
            inputs.dedup();
            let path = format!("{name}/flows/flow{i}");
            base.units.push(Unit { id: b.ids.unit, repo_id, kind: UnitKind::Flow, path: path.clone() });
            rl.flows.push((b.ids.unit, path, inputs, *rng.pick(&cats), rng.pick(&host_keys).clone()));
        }
        // flows_of_file
        let mut flows_of_file: Vec<Vec<usize>> = vec![vec![]; nf];
        for (fi, f) in rl.flows.iter().enumerate() {
            for i in &f.2 {
                flows_of_file[*i].push(fi);
            }
        }
        // history
        let mut state: HashMap<String, (Rc<Vec<Id>>, Rc<Vec<Id>>, Id, i64, Id)> = HashMap::new();
        let mut children: HashMap<String, usize> = HashMap::new();
        for c in &commits {
            for p in &c.parents {
                *children.entry(p.clone()).or_default() += 1;
            }
        }
        let mut contents = contents;
        let mut first_content: Vec<Rc<Content>> = contents.drain(..).map(Rc::new).collect();
        let mut repo_history_start = history.len();
        for (ci, jc) in commits.iter().enumerate() {
            let parents: Vec<&String> = jc.parents.iter().filter(|p| state.contains_key(*p)).collect();
            if ci == 0 || parents.is_empty() {
                if ci != 0 {
                    // a second root inside the window: treat as a commit on top of the first root
                }
                if ci == 0 {
                    let mut cw = b.start_commit(repo_id, CommitKind::Root, &[], 0, 0);
                    let mut fv = Vec::with_capacity(nf);
                    for f in 0..nf {
                        let h = b.rng.next_u64() as i64;
                        let uv = b.emit_version(&mut cw, rl.file_units[f], first_content[f].clone(), &[rl.file_paths[f].clone()], &[], h);
                        fv.push(uv);
                    }
                    let fl: Vec<Id> = (0..rl.flows.len()).map(|i| flow_version(&mut b, &mut cw, &rl, i, &fv)).collect();
                    let units = units_of(&rl, &fv, &fl);
                    b.finish_commit(&mut cw, &units, None);
                    cw.changed_files = nf;
                    cw.commit.sha = jc.sha.clone();
                    state.insert(jc.sha.clone(), (Rc::new(fv), Rc::new(fl), cw.commit.id, 0, cw.commit.id));
                    ds_init_commits.push(cw);
                    repo_history_start = history.len();
                    continue;
                }
            }
            let p1 = if parents.is_empty() { &commits[0].sha } else { parents[0] };
            let (pf, pfl, pid, pdepth, pcp) = state[p1].clone();
            let p2 = parents.get(1).map(|p| state[*p].clone());
            let mut pids = vec![pid];
            if let Some(x) = &p2 {
                pids.push(x.2);
            }
            let kind = if p2.is_some() { CommitKind::Merge } else { CommitKind::Main };
            let mut cw = b.start_commit(repo_id, kind, &pids, pdepth + 1, pcp);
            cw.commit.sha = jc.sha.clone();
            let mut fv = (*pf).clone();
            let mut changed = Vec::new();
            for f in &jc.files {
                let Some(&u) = rl.unit_of_file.get(f) else { continue };
                if let Some(x) = &p2 {
                    if x.0[u] != pf[u] {
                        fv[u] = x.0[u];
                        changed.push(u);
                        continue;
                    }
                }
                let h = b.rng.next_u64() as i64;
                let content = b.uv_content.get(&pf[u]).cloned().unwrap_or_else(|| first_content[u].clone());
                fv[u] = b.emit_version(&mut cw, rl.file_units[u], content, &[rl.file_paths[u].clone()], &[], h);
                changed.push(u);
            }
            let mut fl = (*pfl).clone();
            let mut todo: Vec<usize> = changed.iter().flat_map(|u| flows_of_file[*u].iter().cloned()).collect();
            todo.sort();
            todo.dedup();
            for i in todo {
                fl[i] = flow_version(&mut b, &mut cw, &rl, i, &fv);
            }
            let units = units_of(&rl, &fv, &fl);
            let punits = units_of(&rl, &pf, &pfl);
            b.finish_commit(&mut cw, &units, Some(&punits));
            cw.changed_files = changed.len();
            let cid = cw.commit.id;
            if kind == CommitKind::Merge {
                q2_merge.push((ri, cid, pid, p2.as_ref().unwrap().2));
            } else if !changed.is_empty() {
                q2_pc.push((ri, pid, cid));
            }
            state.insert(jc.sha.clone(), (Rc::new(fv), Rc::new(fl), cid, pdepth + 1, cw.checkpoint_id));
            history.push(cw);
        }
        let _ = repo_history_start;
        let head_sha = &commits.last().unwrap().sha;
        let h = state[head_sha].clone();
        rl.head = ((*h.0).clone(), (*h.1).clone(), h.2, h.3, h.4);
        snap_hist.push(h.2);
        // another leaf (a branch head) for the branch-heads case
        if let Some(leaf) = commits.iter().rev().skip(1).find(|c| !children.contains_key(&c.sha) && state.contains_key(&c.sha)) {
            q2_branch.push((ri, h.2, state[&leaf.sha].2));
        } else if let Some(m) = q2_merge.iter().rev().find(|m| m.0 == ri) {
            q2_branch.push((ri, m.2, m.3));
        }
        // evaluation re-run at the root (Q7)
        let root = ds_init_commits.last().unwrap();
        let root: &CommitWrite = root;
        let mut cw = b.start_commit(repo_id, CommitKind::Root, &[], 1, 0);
        b.ids.commit -= 1;
        cw.commit.id = root.commit.id;
        cw.run.commit_id = root.commit.id;
        let root_claims = root.claims.clone();
        let root_run = root.run.id;
        for c in &root_claims {
            let x = rng.f64();
            if x < 0.01 {
                continue;
            }
            let mut c2 = c.clone();
            b.ids.claim += 1;
            c2.id = b.ids.claim;
            c2.unit_version_id = None;
            c2.run_id = cw.run.id;
            if x < 0.02 {
                c2.status = if c.status == Status::Verified { Status::Inferred } else { Status::Verified };
            }
            cw.claims.push(c2);
        }
        params.run_pairs.push((root_run, cw.run.id));
        ds_eval.push(cw);
        params.categories.extend(cats.iter().take(5).cloned());
        loads.push(rl);
        drop(first_content.drain(..));
    }
    let snap_with = |snap: &Snapshot, repo: usize, c: Id| -> Snapshot {
        let mut s = snap.clone();
        s[repo] = c;
        s
    };
    let mut qr = b.rng.fork(424242);
    for _ in 0..4.min(q2_pc.len()) {
        let (r, a, c) = q2_pc[qr.below(q2_pc.len())];
        params.q2_pairs.push(("parent_child".into(), snap_with(&snap_hist, r, a), snap_with(&snap_hist, r, c)));
    }
    for (r, a, c) in q2_branch.iter().take(2) {
        params.q2_pairs.push(("branch_heads".into(), snap_with(&snap_hist, *r, *a), snap_with(&snap_hist, *r, *c)));
    }
    for (r, m, p1, p2) in q2_merge.iter().rev().take(3) {
        params.q2_pairs.push(("merge_parent".into(), snap_with(&snap_hist, *r, *m), snap_with(&snap_hist, *r, *p1)));
        params.q2_pairs.push(("merge_parent".into(), snap_with(&snap_hist, *r, *m), snap_with(&snap_hist, *r, *p2)));
    }
    params.categories.sort();
    params.categories.dedup();
    for _ in 0..10 {
        params.requirements.push(qr.range(1, crate::gen::N_REQUIREMENTS) as Id);
    }
    for _ in 0..10 {
        let r = qr.below(loads.len());
        params.paths.push(qr.pick(&loads[r].file_paths).clone());
    }
    let candidates: Vec<Id> = base.entities.iter().filter(|e| e.kind == "function" || e.kind == "method").map(|e| e.id).collect();
    for _ in 0..10 {
        if !candidates.is_empty() {
            params.entities.push(*qr.pick(&candidates));
        }
    }
    params.repos = base.repos.iter().map(|r| r.id).collect();
    let evb: Vec<Id> = history.iter().flat_map(|c| c.evidence.iter().filter(|e| e.blob_id.is_some()).map(|e| e.id)).take(5000).collect();
    for _ in 0..10 {
        if !evb.is_empty() {
            params.blob_evidence.push(*qr.pick(&evb));
        }
    }

    // write pools on repository 0: same-content new versions, as in the history
    let mut pool = Pools { b, loads };
    let nf0 = pool.loads[0].file_units.len();
    let one = (nf0 / 100).max(1);
    let ten = (nf0 / 10).max(1);
    let w2_1pct = (0..35).map(|_| pool.commit_on_head(0, one, CommitKind::Main, "main")).collect();
    let w2_10pct = (0..35).map(|_| pool.commit_on_head(0, ten, CommitKind::Main, "main")).collect();
    let main_state = pool.loads[0].head.clone();
    let w2_branch = (0..35).map(|_| pool.commit_on_head(0, one, CommitKind::Branch, "long0")).collect::<Vec<_>>();
    pool.loads[0].head = main_state;
    let mut w2_merge = Vec::new();
    for i in 0..35 {
        let main = pool.loads[0].head.clone();
        let fc = pool.commit_on_head(0, one, CommitKind::Feature, &format!("wfeat-{i}"));
        let feat = pool.loads[0].head.clone();
        pool.loads[0].head = main.clone();
        let mc = pool.merge_on_head(0, &feat);
        w2_merge.push((fc, mc));
    }
    let snap_after_w2: Snapshot = pool.loads.iter().map(|l| l.head.2).collect();
    let fork: Vec<_> = pool.loads.iter().map(|l| l.head.clone()).collect();
    let d2 = (0..go.d2_commits).map(|_| pool.commit_on_head(0, one, CommitKind::Main, "main")).collect();
    let mut d3 = Vec::new();
    for k in go.d3_ks.iter().cloned() {
        let mut an = Vec::new();
        for i in 0..k {
            let r = i % pool.loads.len();
            let save = pool.loads[r].head.clone();
            pool.loads[r].head = fork[r].clone();
            let onr = (pool.loads[r].file_units.len() / 100).max(1);
            an.push((0..go.d3_chain).map(|_| pool.commit_on_head(r, onr, CommitKind::Feature, &format!("d3-{k}-{i}"))).collect());
            pool.loads[r].head = save;
        }
        d3.push((k, an));
    }
    notes.push(format!("repositories: {}", repos.join(", ")));
    Ok(Dataset {
        name: "R".into(),
        seed,
        synthetic_notes: notes,
        initial: InitialLoad { base, commits: ds_init_commits, eval: ds_eval },
        history,
        w2_1pct,
        w2_10pct,
        w2_branch,
        w2_merge,
        d2,
        d3,
        cli_small: vec![],
        cli_stress: vec![],
        cli_main_pair: vec![],
        crash_chain: vec![],
        snap_hist,
        snap_after_w2,
        params,
        unit_of_uv: std::mem::take(&mut pool.b.unit_of_uv),
    })
}

fn units_of(rl: &RepoLoad, files: &[Id], flows: &[Id]) -> Vec<(Id, Id)> {
    let mut v: Vec<(Id, Id)> = rl.file_units.iter().cloned().zip(files.iter().cloned()).collect();
    v.extend(rl.flows.iter().map(|f| f.0).zip(flows.iter().cloned()));
    v
}

fn flow_version(b: &mut Builder, cw: &mut CommitWrite, rl: &RepoLoad, i: usize, files: &[Id]) -> Id {
    let (unit, path, inputs, cat, host) = &rl.flows[i];
    let mut h: u64 = 0x51_7cc1_b727_220a;
    for x in inputs {
        h = mix64(h ^ files[*x] as u64);
    }
    let h = (h & i64::MAX as u64) as i64;
    if let Some(uv) = b.flow_versions.get(&(*unit, h)) {
        return *uv;
    }
    let mut c = Content::default();
    for slot in 0..4 {
        let hi = mix64(h as u64 ^ (slot as u64 * 0x9E37));
        if slot >= 2 && hi % 3 == 0 {
            continue;
        }
        let value = format!("{host}#{path}#{slot}");
        let key = claim_key(*cat, "flows_to", None, Some(&value));
        let status = match (hi >> 8) % 20 {
            0 => Status::Retracted,
            1..=6 => Status::Verified,
            7..=12 => Status::Inferred,
            _ => Status::Observed,
        };
        c.specs.push(Spec { subject: *cat, pred: "flows_to", object: None, value: Some(value), key, status, conf: 0.75, n_ev: ((hi >> 24) % 4 + 1) as u8, line: ((hi >> 32) % 2000 + 1) as i32 });
    }
    let paths: Vec<String> = inputs.iter().map(|x| rl.file_paths[*x].clone()).collect();
    let uv = b.emit_version(cw, *unit, Rc::new(c), &paths, &[], h);
    b.flow_versions.insert((*unit, h), uv);
    uv
}

struct Pools {
    b: Builder,
    loads: Vec<RepoLoad>,
}
impl Pools {
    fn commit_on_head(&mut self, r: usize, n: usize, kind: CommitKind, ref_name: &str) -> CommitWrite {
        let (pf, pfl, pid, pd, pcp) = self.loads[r].head.clone();
        let rl = &self.loads[r];
        let mut cw = self.b.start_commit(rl.repo_id, kind, &[pid], pd + 1, pcp);
        cw.ref_name = ref_name.to_string();
        let nf = rl.file_units.len();
        let mut chosen: HashSet<usize> = HashSet::new();
        while chosen.len() < n.min(nf) {
            chosen.insert(self.b.rng.below(nf));
        }
        let mut chosen: Vec<usize> = chosen.into_iter().collect();
        chosen.sort();
        let mut fv = pf.clone();
        for u in &chosen {
            let h = self.b.rng.next_u64() as i64;
            let content = self.b.uv_content[&pf[*u]].clone();
            fv[*u] = self.b.emit_version(&mut cw, rl.file_units[*u], content, &[rl.file_paths[*u].clone()], &[], h);
        }
        let mut fl = pfl.clone();
        let set: HashSet<usize> = chosen.iter().cloned().collect();
        for i in 0..rl.flows.len() {
            if rl.flows[i].2.iter().any(|x| set.contains(x)) {
                fl[i] = flow_version(&mut self.b, &mut cw, rl, i, &fv);
            }
        }
        let units = units_of(rl, &fv, &fl);
        let punits = units_of(rl, &pf, &pfl);
        self.b.finish_commit(&mut cw, &units, Some(&punits));
        cw.changed_files = chosen.len();
        self.loads[r].head = (fv, fl, cw.commit.id, pd + 1, cw.checkpoint_id);
        cw
    }

    fn merge_on_head(&mut self, r: usize, feat: &(Vec<Id>, Vec<Id>, Id, i64, Id)) -> CommitWrite {
        let (pf, pfl, pid, pd, pcp) = self.loads[r].head.clone();
        let rl = &self.loads[r];
        let mut cw = self.b.start_commit(rl.repo_id, CommitKind::Merge, &[pid, feat.2], pd + 1, pcp);
        let fv = feat.0.clone();
        let fl = feat.1.clone();
        let units = units_of(rl, &fv, &fl);
        let punits = units_of(rl, &pf, &pfl);
        self.b.finish_commit(&mut cw, &units, Some(&punits));
        cw.changed_files = fv.iter().zip(pf.iter()).filter(|(a, b)| a != b).count();
        self.loads[r].head = (fv, fl, cw.commit.id, pd + 1, cw.checkpoint_id);
        cw
    }
}

/// Repository directories present under data/real that have all three files.
pub fn available(root: &Path) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("data").join("real")) {
        for e in rd.flatten() {
            let p = e.path();
            if ["commits.jsonl", "nodes.jsonl", "edges.jsonl"].iter().all(|f| p.join(f).exists()) {
                v.push(e.file_name().to_string_lossy().to_string());
            }
        }
    }
    v.sort();
    v
}
