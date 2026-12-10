//! Rows of the benchmark data model and the canonical result types every candidate returns.
//! The data model is the one in DESIGN.md ("Data model used by the benchmark"); it is an
//! assumption for measurement, not the knowledge-model decision.

use serde::{Deserialize, Deserializer, Serialize};

/// Child processes of the E3 harness read commit payloads from JSON; the few `&'static str`
/// fields are leaked on load (short-lived processes, small strings).
fn de_static<'de, D: Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
    let s = String::deserialize(d)?;
    Ok(Box::leak(s.into_boxed_str()))
}
use std::collections::BTreeMap;

pub type Id = i64;

/// A snapshot is one commit per repository, sorted by commit id.
pub type Snapshot = Vec<Id>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Status {
    Observed,
    Inferred,
    Verified,
    Disputed,
    Retracted,
}

impl Status {
    pub const ALL: [Status; 5] = [
        Status::Observed,
        Status::Inferred,
        Status::Verified,
        Status::Disputed,
        Status::Retracted,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Observed => "observed",
            Status::Inferred => "inferred",
            Status::Verified => "verified",
            Status::Disputed => "disputed",
            Status::Retracted => "retracted",
        }
    }
    pub fn parse(s: &str) -> Status {
        match s {
            "observed" => Status::Observed,
            "inferred" => Status::Inferred,
            "verified" => Status::Verified,
            "disputed" => Status::Disputed,
            "retracted" => Status::Retracted,
            other => panic!("unknown status {other}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UnitKind {
    File,
    Flow,
}
impl UnitKind {
    pub fn as_str(self) -> &'static str {
        match self {
            UnitKind::File => "file",
            UnitKind::Flow => "flow",
        }
    }
}

pub const KIND_CATEGORY: &str = "data_category";
pub const KIND_HOST: &str = "external_host";

#[derive(Clone, Debug)]
pub struct Repo {
    pub id: Id,
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Commit {
    pub id: Id,
    pub repo_id: Id,
    pub sha: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommitParent {
    pub commit_id: Id,
    pub parent_id: Id,
    pub ord: i32,
}
#[derive(Clone, Debug)]
pub struct Unit {
    pub id: Id,
    pub repo_id: Id,
    pub kind: UnitKind,
    pub path: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitVersion {
    pub id: Id,
    pub unit_id: Id,
    pub content_hash: i64,
}
#[derive(Clone, Debug)]
pub struct Entity {
    pub id: Id,
    pub repo_id: Id,
    pub kind: String,
    pub key: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Claim {
    pub id: Id,
    pub key: i64,
    /// None only for evaluation re-run claims that are kept for Q7 and belong to no manifest.
    pub unit_version_id: Option<Id>,
    pub run_id: Id,
    pub subject_id: Id,
    pub predicate: String,
    pub object_id: Option<Id>,
    pub value: Option<String>,
    pub status: Status,
    pub confidence: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClaimLink {
    pub src_claim_id: Id,
    #[serde(deserialize_with = "de_static")]
    pub kind: &'static str,
    pub dst_claim_id: Id,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StatusHist {
    pub claim_id: Id,
    pub at: i64,
    pub old_status: Status,
    pub new_status: Status,
    pub actor: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub id: Id,
    pub claim_id: Id,
    #[serde(deserialize_with = "de_static")]
    pub kind: &'static str,
    pub path: String,
    pub line_start: i32,
    pub line_end: i32,
    pub blob_id: Option<Id>,
}
#[derive(Clone, Debug)]
pub struct Requirement {
    pub id: Id,
    pub key: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequirementClaim {
    pub requirement_id: Id,
    pub claim_id: Id,
    #[serde(deserialize_with = "de_static")]
    pub role: &'static str,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub id: Id,
    pub repo_id: Id,
    pub commit_id: Id,
    pub started_at: i64,
    pub tool_versions: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LlmCall {
    pub id: Id,
    pub run_id: Id,
    #[serde(deserialize_with = "de_static")]
    pub model: &'static str,
    pub tokens_in: i64,
    pub tokens_out: i64,
    /// Cost in micro-dollars (integer so that sums are exact on every engine).
    pub cost: i64,
    pub ms: i64,
}
/// Blob bytes are generated on demand from (seed, size) so the dataset does not hold them twice.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blob {
    pub id: Id,
    pub size: usize,
    pub seed: u64,
}
impl Blob {
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.size);
        let mut s = self.seed ^ 0x9E37_79B9_7F4A_7C15;
        while out.len() < self.size {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            for b in z.to_le_bytes() {
                if out.len() < self.size {
                    out.push(b);
                }
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommitKind {
    Root,
    Main,
    Branch,
    Feature,
    Merge,
}

/// Every row one commit adds, written by `w2_commit` in one transaction (and by `w1_bulk_load`
/// for the root commits).
/// Deserialised only from a leaked (`'static`) buffer in E3 child processes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'static"))]
pub struct CommitWrite {
    pub kind: CommitKind,
    /// The named ref (branch) this commit advances, e.g. "main" or a feature branch name.
    /// A projection advances only when its served ref moves (E3 fix F1).
    pub ref_name: String,
    pub commit: Commit,
    pub parents: Vec<CommitParent>,
    pub run: Run,
    pub llm_calls: Vec<LlmCall>,
    pub blobs: Vec<Blob>,
    pub unit_versions: Vec<UnitVersion>,
    pub claims: Vec<Claim>,
    pub evidence: Vec<Evidence>,
    pub links: Vec<ClaimLink>,
    pub req_claims: Vec<RequirementClaim>,
    pub status_hist: Vec<StatusHist>,
    /// The full manifest: (unit id, unit version id) for every unit of the repository at this
    /// commit. The flat variant stores all of it (commit_unit rows).
    pub manifest: Vec<(Id, Id)>,
    /// Delta against the first parent: (unit id, new unit version or None when removed).
    /// The checkpoint+delta variant stores this, plus the full manifest at checkpoints.
    pub delta: Vec<(Id, Option<Id>)>,
    /// Position on the first-parent chain (root = 0).
    pub fp_depth: i64,
    /// The nearest checkpoint commit on the first-parent chain (itself when it is one).
    pub checkpoint_id: Id,
    pub changed_files: usize,
}

impl CommitWrite {
    pub fn row_count(&self) -> usize {
        1 + self.parents.len()
            + 1
            + self.llm_calls.len()
            + self.blobs.len()
            + self.unit_versions.len()
            + self.claims.len()
            + self.evidence.len()
            + self.links.len()
            + self.req_claims.len()
            + self.status_hist.len()
            + self.manifest.len()
    }
    pub fn is_checkpoint(&self) -> bool {
        self.checkpoint_id == self.commit.id
    }
}

/// Stable rows that do not belong to a commit.
#[derive(Clone, Debug, Default)]
pub struct BaseRows {
    pub repos: Vec<Repo>,
    pub units: Vec<Unit>,
    pub entities: Vec<Entity>,
    pub requirements: Vec<Requirement>,
}

/// Everything loaded by W1: base rows, the root commit of every repository, and the evaluation
/// re-run per repository (Q7).
#[derive(Clone, Debug)]
pub struct InitialLoad {
    pub base: BaseRows,
    pub commits: Vec<CommitWrite>,
    /// Evaluation re-runs: runs, llm calls, blobs and claims with no unit version.
    pub eval: Vec<CommitWrite>,
}

// ---------------------------------------------------------------- canonical results

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Locator {
    pub kind: String,
    pub path: String,
    pub line_start: i32,
    pub line_end: i32,
}

/// Q1 paths in normalised form: every path as its claim-id sequence, and for every edge claim
/// that appears in any path its status and evidence locators (evidence is a function of the
/// claim, so it is not repeated per path).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathsResult {
    pub paths: Vec<Vec<Id>>,
    pub edges: BTreeMap<Id, (Status, Vec<Locator>)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DiffRow {
    /// 0: present at a only, 1: present at b only
    pub side: u8,
    pub key: i64,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinkedClaim {
    pub kind: String,
    /// 0: the linked claim points at this claim (src = linked), 1: this claim points at it.
    pub dir: u8,
    pub claim_id: Id,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReqClaimRow {
    pub claim_id: Id,
    pub key: i64,
    pub status: Status,
    pub role: String,
    pub evidence: Vec<Locator>,
    pub links: Vec<LinkedClaim>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Affected {
    pub claims: Vec<Id>,
    pub entities: Vec<Id>,
    pub requirements: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leak {
    pub category: Id,
    pub host: Id,
    pub dist: u32,
    /// One shortest path (claim ids). Not unique, so it is validated, not compared.
    pub path: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClaimRow {
    pub id: Id,
    pub key: i64,
    pub subject_id: Id,
    pub predicate: String,
    pub object_id: Option<Id>,
    pub value: Option<String>,
    pub status: Status,
    pub evidence: Vec<Locator>,
}

/// One row of the Q6 export: a claim joined with one of its evidence rows (or none).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportRow {
    pub claim_id: Id,
    pub key: i64,
    pub unit_version_id: Id,
    pub run_id: Id,
    pub subject_id: Id,
    pub predicate: String,
    pub object_id: Option<Id>,
    pub value: Option<String>,
    pub status: Status,
    pub confidence: f64,
    pub evidence_id: Option<Id>,
    pub ev_kind: Option<String>,
    pub ev_path: Option<String>,
    pub ev_line_start: Option<i32>,
    pub ev_line_end: Option<i32>,
    pub ev_blob_id: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RunDiffRow {
    pub key: i64,
    pub status1: Option<Status>,
    pub status2: Option<Status>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RunSummary {
    pub run_id: Id,
    pub commit_id: Id,
    pub started_at: i64,
    pub calls: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost: i64,
    pub ms: i64,
}

/// A relation edge of one snapshot, as a projection stores it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EdgeRow {
    pub claim_id: Id,
    pub key: i64,
    pub src: Id,
    pub dst: Id,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRow {
    pub id: Id,
    pub kind: String,
}

// ---------------------------------------------------------------- canonical hashing

/// Incremental canonical hasher. Every result type feeds its fields in a fixed order.
pub struct Canon(blake3::Hasher, pub u64);
impl Default for Canon {
    fn default() -> Self {
        Canon(blake3::Hasher::new(), 0)
    }
}
impl Canon {
    pub fn i(&mut self, v: i64) {
        self.0.update(&v.to_le_bytes());
    }
    pub fn s(&mut self, v: &str) {
        self.i(v.len() as i64);
        self.0.update(v.as_bytes());
    }
    pub fn os(&mut self, v: &Option<String>) {
        match v {
            Some(s) => {
                self.i(1);
                self.s(s)
            }
            None => self.i(-1),
        }
    }
    pub fn oi(&mut self, v: Option<i64>) {
        match v {
            Some(x) => {
                self.i(1);
                self.i(x)
            }
            None => self.i(-1),
        }
    }
    pub fn st(&mut self, v: Status) {
        self.s(v.as_str())
    }
    pub fn loc(&mut self, l: &Locator) {
        self.s(&l.kind);
        self.s(&l.path);
        self.i(l.line_start as i64);
        self.i(l.line_end as i64);
    }
    pub fn locs(&mut self, ls: &[Locator]) {
        self.i(ls.len() as i64);
        for l in ls {
            self.loc(l)
        }
    }
    pub fn row(&mut self) {
        self.1 += 1;
    }
    pub fn finish(&self) -> String {
        self.0.finalize().to_hex()[..16].to_string()
    }
}

/// A canonical digest of a result: a short hash plus a row count.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Digest {
    pub hash: String,
    pub rows: u64,
}

pub trait Canonical {
    fn digest(&self) -> Digest;
}

fn done(c: Canon) -> Digest {
    Digest {
        hash: c.finish(),
        rows: c.1,
    }
}

impl Canonical for PathsResult {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut paths = self.paths.clone();
        paths.sort();
        for p in &paths {
            c.i(p.len() as i64);
            for x in p {
                c.i(*x)
            }
            c.row();
        }
        for (id, (st, locs)) in &self.edges {
            c.i(*id);
            c.st(*st);
            let mut l = locs.clone();
            l.sort();
            c.locs(&l);
        }
        done(c)
    }
}
impl Canonical for Vec<Id> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v = self.clone();
        v.sort();
        for x in v {
            c.i(x);
            c.row()
        }
        done(c)
    }
}
impl Canonical for Vec<DiffRow> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v = self.clone();
        v.sort();
        v.dedup();
        for r in v {
            c.i(r.side as i64);
            c.i(r.key);
            c.st(r.status);
            c.row()
        }
        done(c)
    }
}
impl Canonical for Vec<ReqClaimRow> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v = self.clone();
        for r in v.iter_mut() {
            r.evidence.sort();
            r.links.sort();
        }
        v.sort();
        for r in v {
            c.i(r.claim_id);
            c.i(r.key);
            c.st(r.status);
            c.s(&r.role);
            c.locs(&r.evidence);
            c.i(r.links.len() as i64);
            for l in &r.links {
                c.s(&l.kind);
                c.i(l.dir as i64);
                c.i(l.claim_id);
                c.st(l.status);
            }
            c.row()
        }
        done(c)
    }
}
impl Canonical for Affected {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        for v in [&self.claims, &self.entities, &self.requirements] {
            let mut v = v.clone();
            v.sort();
            v.dedup();
            c.i(v.len() as i64);
            for x in v {
                c.i(x);
                c.row()
            }
        }
        done(c)
    }
}
/// Q5 canonical part: the (category, host, shortest distance) triples. Paths are validated
/// separately by the harness because a shortest path is not unique.
impl Canonical for Vec<Leak> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v: Vec<(Id, Id, u32)> = self.iter().map(|l| (l.category, l.host, l.dist)).collect();
        v.sort();
        for (a, b, d) in v {
            c.i(a);
            c.i(b);
            c.i(d as i64);
            c.row()
        }
        done(c)
    }
}
impl Canonical for Vec<ClaimRow> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v = self.clone();
        v.sort_by_key(|r| r.id);
        for mut r in v {
            r.evidence.sort();
            c.i(r.id);
            c.i(r.key);
            c.i(r.subject_id);
            c.s(&r.predicate);
            c.oi(r.object_id);
            c.os(&r.value);
            c.st(r.status);
            c.locs(&r.evidence);
            c.row()
        }
        done(c)
    }
}
impl Canonical for Vec<RunDiffRow> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v = self.clone();
        v.sort();
        for r in v {
            c.i(r.key);
            c.oi(r.status1.map(|s| s as i64));
            c.oi(r.status2.map(|s| s as i64));
            c.row()
        }
        done(c)
    }
}
impl Canonical for Vec<RunSummary> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        let mut v = self.clone();
        v.sort();
        for r in v {
            for x in [r.run_id, r.commit_id, r.started_at, r.calls, r.tokens_in, r.tokens_out, r.cost, r.ms] {
                c.i(x)
            }
            c.row()
        }
        done(c)
    }
}
impl Canonical for Option<Vec<u8>> {
    fn digest(&self) -> Digest {
        let mut c = Canon::default();
        match self {
            Some(b) => {
                c.i(b.len() as i64);
                c.0.update(b);
                c.row()
            }
            None => c.i(-1),
        }
        done(c)
    }
}

/// Streaming hash of export rows, which must arrive in canonical order (claim id, evidence id).
#[derive(Default)]
pub struct ExportHasher {
    c: Canon,
}
impl ExportHasher {
    pub fn push(&mut self, r: &ExportRow) {
        let c = &mut self.c;
        c.i(r.claim_id);
        c.i(r.key);
        c.i(r.unit_version_id);
        c.i(r.run_id);
        c.i(r.subject_id);
        c.s(&r.predicate);
        c.oi(r.object_id);
        c.os(&r.value);
        c.st(r.status);
        c.i(r.confidence.to_bits() as i64);
        c.oi(r.evidence_id);
        c.os(&r.ev_kind);
        c.os(&r.ev_path);
        c.oi(r.ev_line_start.map(|x| x as i64));
        c.oi(r.ev_line_end.map(|x| x as i64));
        c.oi(r.ev_blob_id);
        c.row();
    }
    pub fn digest(self) -> Digest {
        done(self.c)
    }
}

// ---------------------------------------------------------------- small deterministic RNG

/// SplitMix64. Fixed algorithm so a seed means the same data on every build.
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.0)
    }
    /// Uniform in [0, n).
    pub fn below(&mut self, n: usize) -> usize {
        assert!(n > 0);
        ((self.next_u64() as u128 * n as u128) >> 64) as usize
    }
    pub fn range(&mut self, lo: usize, hi_incl: usize) -> usize {
        lo + self.below(hi_incl - lo + 1)
    }
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.f64() < p
    }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
    /// Poisson-ish small count with the given mean (sum of Bernoulli trials).
    pub fn count(&mut self, mean: f64) -> usize {
        let whole = mean.floor() as usize;
        whole + usize::from(self.chance(mean - mean.floor()))
    }
    pub fn fork(&mut self, salt: u64) -> Rng {
        Rng(self.next_u64() ^ mix64(salt))
    }
}

pub fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Stable claim key: hash of (subject, predicate, object or value).
pub fn claim_key(subject: Id, predicate: &str, object: Option<Id>, value: Option<&str>) -> i64 {
    let mut h = blake3::Hasher::new();
    h.update(&subject.to_le_bytes());
    h.update(predicate.as_bytes());
    h.update(&[0]);
    match (object, value) {
        (Some(o), _) => {
            h.update(b"o");
            h.update(&o.to_le_bytes());
        }
        (None, Some(v)) => {
            h.update(b"v");
            h.update(v.as_bytes());
        }
        (None, None) => {
            h.update(b"n");
        }
    }
    let b = h.finalize();
    // keep it positive so it reads well in SQL
    (i64::from_le_bytes(b.as_bytes()[..8].try_into().unwrap())) & i64::MAX
}
