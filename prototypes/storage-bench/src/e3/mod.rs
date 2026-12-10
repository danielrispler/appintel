//! E3: the corrected storage re-benchmark (docs/prototypes/storage-rebenchmark-e3-protocol.md).
//! Two candidates, `sqlite-delta+petgraph` and `pg-delta+petgraph`, both with checkpoint+delta
//! manifests, the petgraph projection, the `step` SQL formulation and the E3 engine settings.
//! Every output goes under `--out` (default `results-e3/`); the original `results/` is never
//! written.

pub mod child;
pub mod migrate;
pub mod procs;
pub mod rows;
pub mod run;
pub mod selftest;
pub mod summary;

use crate::backends::lifecycle::{self, Cluster};
use crate::backends::pg::PgStore;
use crate::backends::projected::ProjectedStore;
use crate::backends::sqlite::SqliteStore;
use crate::backends::{Manifest, RecordStore};
use crate::gen::{Dataset, GenOpts};
use crate::harness::Op;
use crate::model::*;
use crate::reference::Reference;
use crate::store::*;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

// ---------------------------------------------------------------- counting allocator (F12)

pub mod alloc {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicI64, Ordering};
    pub static LIVE: AtomicI64 = AtomicI64::new(0);
    /// Counts live heap bytes; one relaxed atomic per allocation and free.
    pub struct Counting;
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                LIVE.fetch_add(l.size() as i64, Ordering::Relaxed);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) };
            LIVE.fetch_sub(l.size() as i64, Ordering::Relaxed);
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc_zeroed(l) };
            if !p.is_null() {
                LIVE.fetch_add(l.size() as i64, Ordering::Relaxed);
            }
            p
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, n) };
            if !q.is_null() {
                LIVE.fetch_add(n as i64 - l.size() as i64, Ordering::Relaxed);
            }
            q
        }
    }
    pub fn live() -> i64 {
        LIVE.load(Ordering::Relaxed)
    }
}

// ---------------------------------------------------------------- candidates

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cand {
    /// `sync_full`: `synchronous=FULL` (gated) or NORMAL (information only)
    Sqlite { sync_full: bool },
    Pg,
}

impl Cand {
    pub fn parse(name: &str, sync: &str) -> Result<Cand> {
        Ok(match name {
            "sqlite-delta+petgraph" | "sqlite" => Cand::Sqlite { sync_full: sync != "normal" },
            "pg-delta+petgraph" | "pg" => Cand::Pg,
            other => bail!("unknown E3 candidate {other}"),
        })
    }
    pub fn label(&self) -> String {
        match self {
            Cand::Sqlite { sync_full: true } => "sqlite-delta+petgraph".into(),
            Cand::Sqlite { sync_full: false } => "sqlite-delta+petgraph[normal]".into(),
            Cand::Pg => "pg-delta+petgraph".into(),
        }
    }
    pub fn short(&self) -> &'static str {
        match self {
            Cand::Sqlite { .. } => "sqlite",
            Cand::Pg => "pg",
        }
    }
    pub fn sync_arg(&self) -> &'static str {
        match self {
            Cand::Sqlite { sync_full: false } => "normal",
            _ => "full",
        }
    }
}

/// The benchmark root; `BENCH_ROOT` overrides it (the F13 test runs against a copy).
pub fn root() -> PathBuf {
    std::env::var("BENCH_ROOT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

pub fn pg_bin() -> Result<PathBuf> {
    lifecycle::find_bin(&root().join(".tools").join("postgresql"))
}

pub fn sqlite_path(name: &str) -> Result<PathBuf> {
    let d = lifecycle::app_dir().join(name);
    std::fs::create_dir_all(&d)?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))?;
    Ok(d.join("store.db"))
}

pub fn remove_store(cand: Cand, name: &str) -> Result<()> {
    match cand {
        Cand::Sqlite { .. } => {
            let d = lifecycle::app_dir().join(name);
            if d.exists() {
                std::fs::remove_dir_all(&d)?;
            }
            Ok(())
        }
        Cand::Pg => Cluster::new(name, &pg_bin()?).destroy(),
    }
}

/// Open (or create) a SQLite record store with the E3 settings.
pub fn open_sqlite(name: &str, sync_full: bool, create: bool) -> Result<SqliteStore> {
    let p = sqlite_path(name)?;
    if create {
        for suf in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suf}", p.display()));
        }
    } else if !p.exists() {
        bail!("no SQLite store {}", p.display());
    }
    SqliteStore::open_e3(p, Manifest::Delta, name, sync_full)
}

/// Open (or create) a PostgreSQL record store on a managed cluster.
pub fn open_pg(name: &str, create: bool) -> Result<(PgStore, Value)> {
    let c = Cluster::new(name, &pg_bin()?);
    let mut init_s = None;
    if create {
        c.destroy()?;
        init_s = Some(c.init()?);
    }
    let (s, rep) = PgStore::open_managed(c, Manifest::Delta, name)?;
    Ok((s, json!({"start": rep, "init_s": init_s})))
}

/// Run `$body` with `$r` bound to the candidate's record store (SQLite or PostgreSQL).
#[macro_export]
macro_rules! with_rec {
    ($cand:expr, $name:expr, $create:expr, |$r:ident, $open:ident| $body:expr) => {
        match $cand {
            $crate::e3::Cand::Sqlite { sync_full } => {
                let t = std::time::Instant::now();
                let $r = $crate::e3::open_sqlite($name, sync_full, $create)?;
                let $open = serde_json::json!({"open_s": t.elapsed().as_secs_f64()});
                $body
            }
            $crate::e3::Cand::Pg => {
                let t = std::time::Instant::now();
                let ($r, mut o) = $crate::e3::open_pg($name, $create)?;
                o["open_s"] = serde_json::json!(t.elapsed().as_secs_f64());
                let $open = o;
                $body
            }
        }
    };
}

/// A clone of a fixture store under a new name (APFS clone; the PostgreSQL fixture is stopped).
pub fn clone_fixture(cand: Cand, fixture: &str, name: &str) -> Result<()> {
    match cand {
        Cand::Sqlite { .. } => {
            let src = sqlite_path(fixture)?;
            if !src.exists() {
                bail!("fixture {fixture} missing: run `e3 fixture` first");
            }
            let _ = remove_store(cand, name);
            let dst = sqlite_path(name)?;
            let st = std::process::Command::new("cp").arg("-c").arg(&src).arg(&dst).status()?;
            if !st.success() {
                bail!("cp -c failed");
            }
            Ok(())
        }
        Cand::Pg => {
            let c = Cluster::new(fixture, &pg_bin()?);
            if !c.data.exists() {
                bail!("fixture {fixture} missing: run `e3 fixture` first");
            }
            c.clone_to(name).map(|_| ())
        }
    }
}

pub fn fixture_name(cand: Cand, size: &str) -> String {
    format!("fx-{}-{}", cand.short(), size)
}

// ---------------------------------------------------------------- datasets

/// The single set of generator options every E3 command uses, so that every command sees the
/// same commits. D3 chains are generated only when asked for (D3 is cut first).
pub fn gen_opts(size: &str, d3: bool) -> GenOpts {
    let (cli_small, cli_stress, crash) = if size == "R" { (0, 0, 0) } else { (CLI_SMALL, 8, CRASH_CHAIN) };
    GenOpts { d2_commits: D2_COMMITS, d3_chain: if d3 { D3_CHAIN } else { 1 }, d3_ks: if d3 { vec![1, 2, 4, 8] } else { vec![] }, cli_small, cli_stress, crash_chain: crash }
}
pub const D2_COMMITS: usize = 1500;
pub const D3_CHAIN: usize = 400;
/// rounds x (1 + 4 + 8) processes, plus spare
pub const CLI_ROUNDS: usize = 6;
pub const CLI_NS: [usize; 3] = [1, 4, 8];
pub const CLI_SMALL: usize = CLI_ROUNDS * 13 + 8;
/// Long enough for the 1.5 s random window at up to 1,000 commits/s with a 2x margin; the crash
/// test measures the rate and records the margin (protocol P8).
pub const CRASH_CHAIN: usize = 3000;

pub fn load_dataset(size: &str, seed: u64, d3: bool) -> Result<Dataset> {
    let go = gen_opts(size, d3);
    if size == "R" {
        crate::real::load_with(&root(), &["cal.com".to_string()], seed, &go)
    } else {
        Ok(crate::gen::generate_with(size, seed, &go))
    }
}

/// A commit payload for a child process: the manifest is dropped for non-checkpoint commits,
/// which the checkpoint+delta stores do not read.
pub fn payload(c: &CommitWrite) -> CommitWrite {
    let mut c = c.clone();
    if !c.is_checkpoint() {
        c.manifest = vec![];
    }
    c
}

pub fn write_payload(path: &Path, commits: &[CommitWrite]) -> Result<()> {
    let v: Vec<CommitWrite> = commits.iter().map(payload).collect();
    std::fs::write(path, serde_json::to_vec(&v)?)?;
    Ok(())
}

pub fn read_payload(path: &Path) -> Result<Vec<CommitWrite>> {
    let s: &'static str = Box::leak(std::fs::read_to_string(path)?.into_boxed_str());
    Ok(serde_json::from_str(s)?)
}

// ---------------------------------------------------------------- ref tracker (G1 oracle)

/// The harness's own record of every ref head, updated from the writes it submits. The
/// projection is checked against this, never against itself.
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    pub refs: HashMap<(Id, String), Id>,
    pub repos: Vec<Id>,
}

impl Tracker {
    pub fn new(repos: &[Id]) -> Tracker {
        Tracker { refs: HashMap::new(), repos: repos.to_vec() }
    }
    pub fn get(&self, repo: Id, name: &str) -> Option<Id> {
        self.refs.get(&(repo, name.to_string())).cloned()
    }
    pub fn set(&mut self, repo: Id, name: &str, head: Id) {
        self.refs.insert((repo, name.to_string()), head);
    }
    pub fn wrote(&mut self, c: &CommitWrite) {
        self.set(c.commit.repo_id, &c.ref_name, c.commit.id);
    }
    /// main heads in repository order
    pub fn main(&self) -> Vec<Id> {
        self.repos.iter().map(|r| self.get(*r, "main").unwrap_or(-1)).collect()
    }
}

// ---------------------------------------------------------------- reference digests

pub struct Oracle {
    pub r: Reference,
    cache: HashMap<(String, Vec<Id>, u64), Digest>,
    pub written_version: u64,
}

impl Oracle {
    pub fn new(ds: &Dataset) -> Oracle {
        let mut r = Reference::new(ds);
        r.written = Some(HashSet::new());
        let mut o = Oracle { r, cache: HashMap::new(), written_version: 0 };
        for c in ds.initial.commits.iter().chain(ds.initial.eval.iter()) {
            o.wrote(c);
        }
        o
    }
    pub fn wrote(&mut self, c: &CommitWrite) {
        let w = self.r.written.get_or_insert_with(HashSet::new);
        w.extend(c.claims.iter().map(|x| x.id));
        self.written_version += 1;
    }
    /// Reset the written set to the fixture's contents (W1 + history), with the store.
    pub fn reset_to_fixture(&mut self, ds: &Dataset) {
        self.r.written = Some(HashSet::new());
        self.cache.clear();
        self.written_version += 1;
        for c in ds.initial.commits.iter().chain(ds.initial.eval.iter()).chain(ds.history.iter()) {
            self.wrote(c);
        }
    }
    /// Q5 results whose witness paths are not valid paths at `snap`.
    pub fn invalid_witnesses(&mut self, leaks: &[Leak], snap: &[Id]) -> usize {
        let m: HashMap<Id, (Id, Id, Status)> = self.r.snap_edges(snap).into_iter().map(|e| (e.claim_id, (e.src, e.dst, e.status))).collect();
        leaks.iter().filter(|l| !crate::backends::projected::valid_witness(l, &m)).count()
    }
    pub fn digest(&mut self, op: &Op, snap: &[Id], ds: &Dataset) -> Result<Digest> {
        // only Q3 depends on the written set; other results depend on the snapshot alone
        if matches!(op, Op::Q3(_)) && std::env::var("E3_INJECT_MISMATCH").is_ok() {
            // F13 self-test only: a deliberate mismatch
            return Ok(Digest { hash: "injected-mismatch".into(), rows: 0 });
        }
        let ver = if matches!(op, Op::Q3(_)) { self.written_version } else { 0 };
        let k = (op.key(), snap.to_vec(), ver);
        if let Some(d) = self.cache.get(&k) {
            return Ok(d.clone());
        }
        let d = crate::harness::call(&mut self.r, op, snap, ds)?.digest;
        self.cache.insert(k, d.clone());
        Ok(d)
    }
    /// Expected (removed, added) edge counts of a served-ref move from `old` to `new`.
    pub fn delta_counts(&self, old: Id, new: Id) -> (usize, usize) {
        let a: HashSet<Id> = self.r.manifest_of(old).iter().cloned().collect();
        let b: HashSet<Id> = self.r.manifest_of(new).iter().cloned().collect();
        let gone: Vec<Id> = a.difference(&b).cloned().collect();
        let added: Vec<Id> = b.difference(&a).cloned().collect();
        (self.r.uv_relation_claims(&gone), self.r.uv_relation_claims(&added))
    }
}

// ---------------------------------------------------------------- timed calls

/// The result of one call, materialised inside the timer and hashed outside it.
pub enum Out {
    D(Box<dyn Canonical>),
    Leaks(Vec<Leak>),
    Count(u64),
}

/// Call one operation; the result is fully materialised when this returns.
pub fn call_raw(s: &mut dyn Reads, op: &Op, snap: &[Id], ds: &Dataset) -> Result<Out> {
    Ok(match op {
        Op::Q1Paths(c, h) => Out::D(Box::new(s.q1_paths(*c, *h, snap)?)),
        Op::Q1Reach(c, h) => Out::D(Box::new(s.q1_reach(*c, *h, snap)?)),
        Op::Q2Flow(i) => {
            let (_, a, b) = &ds.params.q2_pairs[*i];
            Out::D(Box::new(s.q2_flow_diff(a, b)?))
        }
        Op::Q2Edge(i) => {
            let (_, a, b) = &ds.params.q2_pairs[*i];
            Out::D(Box::new(s.q2_edge_diff(a, b)?))
        }
        Op::Q3(r) => Out::D(Box::new(s.q3_requirement(*r, snap)?)),
        Op::Q4(p) => Out::D(Box::new(s.q4_affected(p, snap)?)),
        Op::Q5 => Out::Leaks(s.q5_any_leak(snap)?),
        Op::Q6N(e) => Out::D(Box::new(s.q6_neighbourhood(*e, snap)?)),
        Op::Q6E => {
            let mut n = 0u64;
            s.q6_export(snap, &mut |_| n += 1)?;
            Out::Count(n)
        }
        Op::Q7(a, b) => Out::D(Box::new(s.q7_run_diff(*a, *b)?)),
        Op::Q8Runs(r) => Out::D(Box::new(s.q8_runs(*r)?)),
        Op::Q8Blob(e) => Out::D(Box::new(s.q8_blob(*e)?)),
    })
}

impl Out {
    pub fn digest(&self) -> Option<Digest> {
        match self {
            Out::D(d) => Some(d.digest()),
            Out::Leaks(l) => Some(l.digest()),
            Out::Count(_) => None,
        }
    }
}

/// Graph operations the projection must answer at a served head.
pub fn is_graph(op: &Op) -> bool {
    matches!(op, Op::Q1Paths(..) | Op::Q1Reach(..) | Op::Q4(..) | Op::Q5 | Op::Q6N(..))
}

/// Registered sample counts (protocol section 6).
pub const WARMUP: usize = 5;
pub const TIMED: usize = 30;
/// A cell that has not collected its registered samples within this time is incomplete.
pub const CELL_CAP_S: f64 = 600.0;
/// A single call over this limit is a failure of its cell (protocol section 6).
pub const CALL_LIMIT_S: f64 = 120.0;

/// One timed cell: warm-up plus registered calls cycling through `ops`, every call checked
/// against the reference (outside the timer) and, for graph operations at the served head,
/// against the projection hit counter. Errors are failures, never missing samples.
pub fn cell<R: RecordStore>(p: &mut ProjectedStore<R>, o: &mut Oracle, ds: &Dataset, ops: &[Op], snap: &[Id], served: bool, warm: usize, n: usize) -> Value {
    let mut samples = Vec::with_capacity(n);
    let mut errors: Vec<String> = vec![];
    let mut mismatches = 0u64;
    let mut hit_violations = 0u64;
    let start = Instant::now();
    let mut complete = true;
    for i in 0..(warm + n) {
        if start.elapsed().as_secs_f64() > CELL_CAP_S {
            complete = false;
            break;
        }
        let op = &ops[i % ops.len()];
        let (h0, f0) = p.local_counters();
        let t = Instant::now();
        let r = call_raw(p, op, snap, ds);
        let dt = t.elapsed().as_secs_f64();
        let (h1, f1) = p.local_counters();
        if dt > CALL_LIMIT_S {
            errors.push(format!("{op:?}: call took {dt:.1} s, over the {CALL_LIMIT_S} s limit"));
            complete = false;
            break;
        }
        match r {
            Err(e) => errors.push(format!("{e:#}").chars().take(200).collect()),
            Ok(out) => {
                if let Out::Leaks(l) = &out {
                    if o.invalid_witnesses(l, snap) > 0 {
                        mismatches += 1;
                    }
                }
                if let Some(d) = out.digest() {
                    match o.digest(op, snap, ds) {
                        Ok(want) if want == d => {}
                        _ => mismatches += 1,
                    }
                }
                if served && is_graph(op) && (h1 - h0 != 1 || f1 != f0) {
                    hit_violations += 1;
                }
                if i >= warm {
                    samples.push(dt);
                }
            }
        }
    }
    let complete = complete && samples.len() == n;
    // an incomplete cell fails its gate
    let failed = !errors.is_empty() || mismatches > 0 || hit_violations > 0 || !complete;
    let mut v = stats_raw(&samples);
    v["registered"] = json!(n);
    v["complete"] = json!(complete);
    v["errors"] = json!(errors);
    v["mismatches"] = json!(mismatches);
    v["hit_violations"] = json!(hit_violations);
    v["failed"] = json!(failed);
    v
}

/// Nearest-rank quantiles (protocol section 6) plus every raw sample in seconds, unrounded.
pub fn stats_raw(v: &[f64]) -> Value {
    if v.is_empty() {
        return json!({"n": 0, "samples_s": []});
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| s[((p * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1];
    json!({"n": s.len(), "p50_s": q(0.5), "p95_s": q(0.95), "max_s": s[s.len() - 1], "samples_s": v})
}

// ---------------------------------------------------------------- writes

/// Write with a ref compare-and-swap; retry only transient pre-commit errors, under one
/// deadline, reconciling by commit id before each retry. A failure after the commit is
/// returned as an error and never retried.
pub fn write_ref<R: RecordStore>(p: &mut ProjectedStore<R>, c: &CommitWrite, expected_old: Option<Id>, retries: &mut u64) -> Result<bool> {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match p.w2_commit_ref(c, expected_old) {
            Ok(b) => return Ok(b),
            Err(e) => {
                match p.rec().presence(c) {
                    Ok(x) if x.commit_row > 0 => return Err(e.context(format!("commit {} is committed; failure after commit (not retried)", c.commit.id))),
                    Ok(_) => {}
                    // the outcome is unknown: never replay
                    Err(le) => return Err(e.context(format!("commit {} uncertain: presence lookup failed ({le:#}); not retried", c.commit.id))),
                }
                if crate::backends::is_transient(&e) && Instant::now() < deadline {
                    *retries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                return Err(e);
            }
        }
    }
}

/// The original retry loop (every error, 20 times), kept only for the negative control.
pub fn legacy_write_retry(s: &mut dyn Store, c: &CommitWrite, errors: &mut BTreeMap<String, u64>) -> Result<()> {
    for attempt in 0..20 {
        match s.w2_commit(c) {
            Ok(()) => return Ok(()),
            Err(e) => {
                *errors.entry(format!("{e:#}").chars().take(120).collect()).or_default() += 1;
                if attempt == 19 {
                    return Err(e);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
    unreachable!()
}

// ---------------------------------------------------------------- output

pub fn out_dir(out: &Path, sub: &str) -> Result<PathBuf> {
    let d = out.join(sub);
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

pub fn write_json(path: &Path, v: &Value) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(v)?).with_context(|| format!("write {}", path.display()))
}

pub fn epoch_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3
}

/// The harness commit (and whether the tree had changes) and the Cal.com input hashes.
pub fn provenance() -> Value {
    let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(root()).args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let mut cal = serde_json::Map::new();
    let d = root().join("data").join("real").join("cal.com");
    for f in ["commits.jsonl", "nodes.jsonl", "edges.jsonl", "stats.json"] {
        if let Ok(b) = std::fs::read(d.join(f)) {
            cal.insert(f.into(), json!(blake3::hash(&b).to_hex().to_string()));
        }
    }
    json!({"harness_commit": git(&["rev-parse", "HEAD"]), "tree_dirty": git(&["status", "--porcelain", "--", "."]).map(|s| !s.is_empty()), "calcom_blake3": cal})
}

pub fn env_meta() -> Value {
    json!({
        "provenance": provenance(),
        "machine": crate::report::machine_meta(0, "", 0.0),
        "sqlite": rusqlite::version(),
        "pg_bin": pg_bin().ok().map(|b| crate::backends::pg::version_of(b.parent().unwrap())),
        "app_dir": lifecycle::app_dir(),
    })
}
