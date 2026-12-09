//! Correctness comparison, timing, D2 and D3 concurrency, resource sampling and JSON results.

use crate::backends::{self, is_timeout};
use crate::gen::Dataset;
use crate::model::*;
use crate::reference::Reference;
use crate::store::*;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Opts {
    pub root: PathBuf,
    pub iters: usize,
    pub warmup: usize,
    pub hops: Vec<u32>,
    pub variants: Vec<String>,
    pub default_variant: String,
    pub sweep_limit: Duration,
    pub skip_d2: bool,
    pub skip_d3: bool,
    pub keep_data: bool,
    pub d2_secs: u64,
    pub quick: bool,
}

// ---------------------------------------------------------------- operations

#[derive(Clone, Debug)]
pub enum Op {
    Q1Paths(Id, u32),
    Q1Reach(Id, u32),
    Q2Flow(usize),
    Q2Edge(usize),
    Q3(Id),
    Q4(String),
    Q5,
    Q6N(Id),
    Q6E,
    Q7(Id, Id),
    Q8Runs(Id),
    Q8Blob(Id),
}

impl Op {
    pub fn key(&self) -> String {
        format!("{self:?}")
    }
    /// Operations whose SQL depends on the graph formulation (cte, temp, step). Q5 always
    /// materialises the snapshot edges into a temp table, so it is measured once.
    pub fn uses_variant(&self) -> bool {
        matches!(self, Op::Q1Paths(..) | Op::Q1Reach(..) | Op::Q4(..) | Op::Q6N(..))
    }
}

/// Full result as text, written next to the log when a check fails (diagnosis only).
pub fn call_debug(s: &mut dyn Reads, op: &Op, snap: &[Id], ds: &Dataset) -> String {
    let r: Result<String> = (|| {
        Ok(match op {
            Op::Q1Paths(c, h) => {
                let mut p = s.q1_paths(*c, *h, snap)?;
                p.paths.sort();
                format!("{p:#?}")
            }
            Op::Q1Reach(c, h) => format!("{:#?}", s.q1_reach(*c, *h, snap)?),
            Op::Q2Flow(i) => format!("{:#?}", s.q2_flow_diff(&ds.params.q2_pairs[*i].1, &ds.params.q2_pairs[*i].2)?),
            Op::Q2Edge(i) => format!("{:#?}", s.q2_edge_diff(&ds.params.q2_pairs[*i].1, &ds.params.q2_pairs[*i].2)?),
            Op::Q3(r) => {
                let mut v = s.q3_requirement(*r, snap)?;
                v.sort();
                format!("{v:#?}")
            }
            Op::Q4(p) => format!("{:#?}", s.q4_affected(p, snap)?),
            Op::Q5 => format!("{:#?}", s.q5_any_leak(snap)?.iter().map(|l| (l.category, l.host, l.dist)).collect::<Vec<_>>()),
            Op::Q6N(e) => {
                let mut v = s.q6_neighbourhood(*e, snap)?;
                v.sort_by_key(|c| c.id);
                format!("{v:#?}")
            }
            Op::Q7(a, b) => format!("{:#?}", s.q7_run_diff(*a, *b)?),
            Op::Q8Runs(r) => format!("{:#?}", s.q8_runs(*r)?),
            _ => "not dumped".into(),
        })
    })();
    r.unwrap_or_else(|e| format!("error: {e:#}"))
}

pub struct CallOut {
    pub digest: Digest,
    pub leaks: Option<Vec<Leak>>,
}

pub fn call(s: &mut dyn Reads, op: &Op, snap: &[Id], ds: &Dataset) -> Result<CallOut> {
    let mut leaks = None;
    let digest = match op {
        Op::Q1Paths(c, h) => s.q1_paths(*c, *h, snap)?.digest(),
        Op::Q1Reach(c, h) => s.q1_reach(*c, *h, snap)?.digest(),
        Op::Q2Flow(i) => {
            let (_, a, b) = &ds.params.q2_pairs[*i];
            s.q2_flow_diff(a, b)?.digest()
        }
        Op::Q2Edge(i) => {
            let (_, a, b) = &ds.params.q2_pairs[*i];
            s.q2_edge_diff(a, b)?.digest()
        }
        Op::Q3(r) => s.q3_requirement(*r, snap)?.digest(),
        Op::Q4(p) => s.q4_affected(p, snap)?.digest(),
        Op::Q5 => {
            let l = s.q5_any_leak(snap)?;
            let d = l.digest();
            leaks = Some(l);
            d
        }
        Op::Q6N(e) => s.q6_neighbourhood(*e, snap)?.digest(),
        Op::Q6E => {
            let mut h = ExportHasher::default();
            s.q6_export(snap, &mut |r| h.push(r))?;
            h.digest()
        }
        Op::Q7(a, b) => s.q7_run_diff(*a, *b)?.digest(),
        Op::Q8Runs(r) => s.q8_runs(*r)?.digest(),
        Op::Q8Blob(e) => s.q8_blob(*e)?.digest(),
    };
    Ok(CallOut { digest, leaks })
}

/// Reference digests, computed once and shared by every candidate.
pub struct RefCache {
    pub r: Reference,
    cache: HashMap<(String, Vec<Id>), Digest>,
    edge_maps: HashMap<Vec<Id>, HashMap<Id, (Id, Id)>>,
}
impl RefCache {
    pub fn new(r: Reference) -> Self {
        RefCache { r, cache: HashMap::new(), edge_maps: HashMap::new() }
    }
    pub fn digest(&mut self, op: &Op, snap: &[Id], ds: &Dataset) -> Result<Digest> {
        let k = (format!("{}@{}", op.key(), self.r.claim_watermark), snap.to_vec());
        if let Some(d) = self.cache.get(&k) {
            return Ok(d.clone());
        }
        let d = call(&mut self.r, op, snap, ds)?.digest;
        self.cache.insert(k, d.clone());
        Ok(d)
    }
    pub fn validate_leaks(&mut self, leaks: &[Leak], snap: &[Id]) -> usize {
        let m = self.edge_maps.entry(snap.to_vec()).or_insert_with(|| self.r.edge_map(snap));
        leaks.iter().filter(|l| !self.r.validate_leak(l, m)).count()
    }
}

// ---------------------------------------------------------------- statistics

pub fn stats(v: &[f64]) -> Value {
    if v.is_empty() {
        return json!({"n": 0});
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| s[((p * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1];
    json!({
        "n": s.len(),
        "p50_ms": round3(pct(0.50) * 1e3),
        "p95_ms": round3(pct(0.95) * 1e3),
        "max_ms": round3(s[s.len() - 1] * 1e3),
        "mean_ms": round3(s.iter().sum::<f64>() / s.len() as f64 * 1e3),
    })
}
pub fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------- resources

pub struct Sampler {
    stop: Arc<AtomicBool>,
    peak: Arc<AtomicU64>,
    handle: Option<std::thread::JoinHandle<()>>,
    pids: Arc<Mutex<Vec<u32>>>,
}

pub fn rss(pids_roots: &[u32], sys: &mut sysinfo::System) -> (u64, u64) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory().with_exe(UpdateKind::Never));
    let me = sysinfo::get_current_pid().ok().and_then(|p| sys.process(p)).map(|p| p.memory()).unwrap_or(0);
    let mut server = 0;
    for (pid, p) in sys.processes() {
        let is_root = pids_roots.contains(&pid.as_u32());
        let is_child = p.parent().is_some_and(|pp: Pid| pids_roots.contains(&pp.as_u32()));
        if is_root || is_child {
            server += p.memory();
        }
    }
    (me, server)
}

impl Sampler {
    pub fn start(pids: Vec<u32>) -> Sampler {
        let stop = Arc::new(AtomicBool::new(false));
        let peak = Arc::new(AtomicU64::new(0));
        let pids = Arc::new(Mutex::new(pids));
        let (s2, p2, pids2) = (stop.clone(), peak.clone(), pids.clone());
        let handle = std::thread::spawn(move || {
            let mut sys = sysinfo::System::new().expect("sysinfo");
            while !s2.load(Ordering::Relaxed) {
                let roots = pids2.lock().unwrap().clone();
                let (a, b) = rss(&roots, &mut sys);
                p2.fetch_max(a + b, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        Sampler { stop, peak, handle: Some(handle), pids }
    }
    pub fn set_pids(&self, p: Vec<u32>) {
        *self.pids.lock().unwrap() = p;
    }
    pub fn sample(&self) -> Value {
        let mut sys = sysinfo::System::new().expect("sysinfo");
        let roots = self.pids.lock().unwrap().clone();
        let (a, b) = rss(&roots, &mut sys);
        json!({"harness_rss_mb": mb(a), "server_rss_mb": mb(b), "total_mb": mb(a + b)})
    }
    pub fn peak_mb(&self) -> f64 {
        mb(self.peak.load(Ordering::Relaxed))
    }
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
pub fn mb(b: u64) -> f64 {
    round3(b as f64 / 1048576.0)
}

// ---------------------------------------------------------------- candidate construction

pub struct Made {
    pub store: Box<dyn Store>,
    pub sqlite_path: Option<PathBuf>,
    pub extra: Value,
    pub create_s: f64,
}

pub fn make_store(name: &str, root: &Path, tag: &str) -> Result<Made> {
    let t = Instant::now();
    #[allow(unused_mut)]
    let mut extra = json!({});
    let data = root.join("data");
    std::fs::create_dir_all(&data)?;
    let store: Box<dyn Store>;
    let mut sqlite_path = None;
    match name {
        #[cfg(feature = "sqlite")]
        "sqlite" | "sqlite-delta" | "sqlite+petgraph" => {
            use crate::backends::sqlite::SqliteStore;
            use crate::backends::Manifest;
            let m = if name == "sqlite-delta" { Manifest::Delta } else { Manifest::Flat };
            let p = data.join(format!("{}-{tag}.db", name.replace('+', "_")));
            for suf in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suf}", p.display()));
            }
            let s = SqliteStore::open(p.clone(), m, name)?;
            sqlite_path = Some(p);
            store = if name == "sqlite+petgraph" {
                #[cfg(feature = "petgraph")]
                {
                    Box::new(backends::projected::ProjectedStore::new(s, "petgraph", name))
                }
                #[cfg(not(feature = "petgraph"))]
                bail!("petgraph feature not enabled")
            } else {
                Box::new(s)
            };
        }
        #[cfg(feature = "pg")]
        "pg" | "pg-delta" | "pg+petgraph" | "pg+ladybug" | "pg+neo4j" => {
            use crate::backends::pg::PgStore;
            use crate::backends::Manifest;
            let m = if name == "pg-delta" { Manifest::Delta } else { Manifest::Flat };
            let mut s = PgStore::create(root, &format!("{}-{tag}", name.replace('+', "_")), m)?;
            let settings = s.settings_report()?;
            extra = json!({"pg_settings": settings, "pg_binary_version": backends::pg::version_of(&s.install_dir()), "pg_install_dir_bytes": backends::dir_size(&s.install_dir())});
            store = match name.split_once('+') {
                Some((_, kind)) => Box::new(backends::projected::ProjectedStore::new(s, kind, name)),
                None => Box::new(s),
            };
        }
        other => bail!("unknown or not compiled candidate {other}"),
    }
    Ok(Made { store, sqlite_path, extra, create_s: t.elapsed().as_secs_f64() })
}

// ---------------------------------------------------------------- the run for one candidate

pub struct Ctx<'a> {
    pub ds: &'a Dataset,
    pub rc: &'a mut RefCache,
    pub opts: &'a Opts,
    pub log: &'a mut dyn FnMut(&str),
}

struct Checks {
    total: usize,
    failed: Vec<Value>,
}
impl Checks {
    fn record(&mut self, what: &str, ok: bool, detail: Value) {
        self.total += 1;
        if !ok {
            self.failed.push(json!({"check": what, "detail": detail}));
        }
    }
}

fn read_ops(ds: &Dataset) -> Vec<(String, Vec<Op>)> {
    let p = &ds.params;
    let mut v: Vec<(String, Vec<Op>)> = Vec::new();
    for kind in ["parent_child", "branch_heads", "merge_parent"] {
        let idx: Vec<usize> = p.q2_pairs.iter().enumerate().filter(|(_, x)| x.0 == kind).map(|(i, _)| i).collect();
        if !idx.is_empty() {
            v.push((format!("q2_flow_diff[{kind}]"), idx.iter().map(|i| Op::Q2Flow(*i)).collect()));
            v.push((format!("q2_edge_diff[{kind}]"), idx.iter().map(|i| Op::Q2Edge(*i)).collect()));
        }
    }
    v.push(("q3_requirement".into(), p.requirements.iter().map(|r| Op::Q3(*r)).collect()));
    v.push(("q4_affected".into(), p.paths.iter().map(|x| Op::Q4(x.clone())).collect()));
    v.push(("q5_any_leak".into(), vec![Op::Q5]));
    v.push(("q6_neighbourhood".into(), p.entities.iter().map(|e| Op::Q6N(*e)).collect()));
    v.push(("q6_export".into(), vec![Op::Q6E]));
    v.push(("q7_run_diff".into(), p.run_pairs.iter().map(|(a, b)| Op::Q7(*a, *b)).collect()));
    v.push(("q8_runs".into(), p.repos.iter().map(|r| Op::Q8Runs(*r)).collect()));
    if !p.blob_evidence.is_empty() {
        v.push(("q8_blob".into(), p.blob_evidence.iter().map(|e| Op::Q8Blob(*e)).collect()));
    }
    v
}

/// Check one call against the reference. Returns the call time.
fn checked_call(ctx: &mut Ctx, s: &mut dyn Store, op: &Op, snap: &[Id], checks: &mut Checks, label: &str) -> Result<f64> {
    let t = Instant::now();
    let out = call(s, op, snap, ctx.ds)?;
    let dt = t.elapsed().as_secs_f64();
    let want = ctx.rc.digest(op, snap, ctx.ds)?;
    let ok = want == out.digest;
    let mut detail = json!({"op": op.key(), "label": label, "want": want, "got": out.digest});
    let mut ok2 = ok;
    if let Some(l) = &out.leaks {
        let bad = ctx.rc.validate_leaks(l, snap);
        detail["invalid_paths"] = json!(bad);
        ok2 = ok && bad == 0;
    }
    if !ok2 {
        (ctx.log)(&format!("  MISMATCH {label} {}: want {:?} got {:?}", op.key(), want, out.digest));
        let dir = ctx.opts.root.join("results").join("raw");
        let n = checks.failed.len();
        if n < 5 {
            let _ = std::fs::write(dir.join(format!("mismatch-{n}-got.txt")), call_debug(s, op, snap, ctx.ds));
            let _ = std::fs::write(dir.join(format!("mismatch-{n}-want.txt")), call_debug(&mut ctx.rc.r, op, snap, ctx.ds));
        }
    }
    checks.record(label, ok2, detail);
    Ok(dt)
}

/// Warm-up plus measured calls cycling through params. Fewer iterations when calls are slow.
fn time_op(ctx: &mut Ctx, s: &mut dyn Store, ops: &[Op], snap: &[Id], first_call_s: f64) -> Result<(Value, Vec<f64>)> {
    let o = ctx.opts;
    if first_call_s > 60.0 {
        // one call already took over a minute (the correctness call): report it alone
        let mut st = stats(&[first_call_s]);
        st["warmup"] = json!(0);
        st["reduced_iterations"] = json!(true);
        st["note"] = json!("single call over 60 s; only the correctness call is reported");
        return Ok((st, vec![first_call_s]));
    }
    let (warm, n) = if first_call_s < 1.0 {
        (o.warmup, o.iters)
    } else {
        (1, ((30.0 / first_call_s) as usize).clamp(3, o.iters))
    };
    for i in 0..warm {
        call(s, &ops[i % ops.len()], snap, ctx.ds)?;
    }
    let mut times = Vec::with_capacity(n);
    let mut rows = 0u64;
    for i in 0..n.max(ops.len().min(o.iters)) {
        let t = Instant::now();
        let out = call(s, &ops[i % ops.len()], snap, ctx.ds)?;
        times.push(t.elapsed().as_secs_f64());
        rows += out.digest.rows;
    }
    let mut st = stats(&times);
    st["warmup"] = json!(warm);
    st["reduced_iterations"] = json!(n < o.iters);
    st["mean_rows"] = json!(rows as f64 / times.len() as f64);
    Ok((st, times))
}

pub fn run_candidate(ctx: &mut Ctx, name: &str, tag: &str) -> Result<Value> {
    let opts = ctx.opts.clone();
    let mut res = json!({"candidate": name});
    (ctx.log)(&format!("== {name}: create"));
    let made = make_store(name, &opts.root, tag)?;
    let mut s = made.store;
    res["create_s"] = json!(round3(made.create_s));
    res["engine_extra"] = made.extra;
    let sqlite_path = made.sqlite_path;
    let out = run_on_store(ctx, &mut s, res, sqlite_path.as_deref());
    // remove the data directory whether the run succeeded or not
    if !opts.keep_data {
        let _ = s.destroy();
    }
    out
}

fn run_on_store(ctx: &mut Ctx, s: &mut Box<dyn Store>, mut res: Value, sqlite_path: Option<&Path>) -> Result<Value> {
    let ds = ctx.ds;
    let opts = ctx.opts.clone();
    let mut checks = Checks { total: 0, failed: vec![] };
    let sampler = Sampler::start(s.server_pids());
    let mut mem = serde_json::Map::new();
    mem.insert("after_create".into(), sampler.sample());

    // W1
    (ctx.log)("  w1 bulk load");
    let ls = s.w1_bulk_load(&ds.initial)?;
    res["w1_bulk_load"] = json!({"rows": ls.rows, "insert_s": round3(ls.insert_s), "index_s": round3(ls.index_s), "analyze_s": round3(ls.analyze_s), "time_to_usable_s": round3(ls.total_s), "rows_per_s": (ls.rows as f64 / ls.total_s).round()});
    mem.insert("after_load".into(), sampler.sample());
    res["disk_after_load"] = disk_json(&s.disk()?);

    // history through W2
    (ctx.log)(&format!("  history: {} commits", ds.history.len()));
    let mut by_kind: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut by_size: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let th = Instant::now();
    let mut hist_rows = 0usize;
    for c in &ds.history {
        let t = Instant::now();
        s.w2_commit(c)?;
        let dt = t.elapsed().as_secs_f64();
        by_kind.entry(format!("{:?}", c.kind)).or_default().push(dt);
        let b = match c.changed_files {
            0..=2 => "files<=2",
            3..=10 => "files 3-10",
            11..=100 => "files 11-100",
            _ => "files>100",
        };
        by_size.entry(b.into()).or_default().push(dt);
        hist_rows += c.row_count();
    }
    let hist_s = th.elapsed().as_secs_f64();
    let analyze_s = s.analyze()?;
    res["history"] = json!({
        "commits": ds.history.len(), "rows": hist_rows, "total_s": round3(hist_s), "analyze_after_s": round3(analyze_s),
        "by_kind": by_kind.iter().map(|(k, v)| (k.clone(), stats(v))).collect::<BTreeMap<_, _>>(),
        "by_files_changed": by_size.iter().map(|(k, v)| (k.clone(), stats(v))).collect::<BTreeMap<_, _>>(),
    });
    let disk = s.disk()?;
    res["disk_after_history"] = disk_json(&disk);
    mem.insert("after_history".into(), sampler.sample());

    // projection build
    let snap = ds.snap_hist.clone();
    let rss_before = sampler.sample();
    let tb = Instant::now();
    s.serve_snapshot(&snap)?;
    let build_s = tb.elapsed().as_secs_f64();
    if let Some(ps) = s.projection_stats() {
        res["projection_build"] = json!({"total_s": build_s, "fetch_s": ps.last_fetch_s, "build_s": ps.last_build_s, "nodes": ps.nodes, "edges": ps.edges, "est_mb": mb(ps.est_bytes), "rss_before": rss_before, "rss_after": sampler.sample()});
    }

    // correctness + timing of reads: the store holds the initial load and the history
    ctx.rc.r.claim_watermark = max_claim(ds.initial.commits.iter().chain(ds.initial.eval.iter()).chain(ds.history.iter()));
    let variants: Vec<String> = {
        let gv = s.graph_variants();
        if gv.len() > 1 {
            opts.variants.iter().filter(|v| gv.contains(v)).cloned().collect()
        } else {
            gv
        }
    };
    let mut ops_out = serde_json::Map::new();
    (ctx.log)("  reads: correctness and timing");
    // snapshot resolution (meaningful for checkpoint+delta)
    {
        let mut times = Vec::new();
        let mut n = 0;
        for i in 0..(opts.warmup + opts.iters) {
            let t = Instant::now();
            n = s.resolve_snapshot_only(&snap)?;
            if i >= opts.warmup {
                times.push(t.elapsed().as_secs_f64());
            }
        }
        let mut st = stats(&times);
        st["units"] = json!(n);
        ops_out.insert("snapshot_resolve".into(), st);
    }
    s.set_graph_variant(&opts.default_variant);
    for (label, ops) in read_ops(ds) {
        let graph = ops[0].uses_variant();
        let vs: Vec<String> = if graph { variants.clone() } else { vec![variants[0].clone()] };
        for v in vs {
            if graph {
                s.set_graph_variant(&v);
            }
            let l = if graph && variants.len() > 1 { format!("{label}[{v}]") } else { label.clone() };
            let mut first = 0.0f64;
            for op in &ops {
                first = first.max(checked_call(ctx, s.as_mut(), op, &snap, &mut checks, &l)?);
            }
            let (st, _) = time_op(ctx, s.as_mut(), &ops, &snap, first)?;
            (ctx.log)(&format!("    {l}: p50 {} ms p95 {} ms", st["p50_ms"], st["p95_ms"]));
            if label == "q6_export" {
                let mut st = st;
                let rows = st["mean_rows"].as_f64().unwrap_or(0.0);
                st["rows_per_s"] = json!((rows / (st["p50_ms"].as_f64().unwrap() / 1e3)).round());
                ops_out.insert(l, st);
            } else {
                ops_out.insert(l, st);
            }
        }
        s.set_graph_variant(&opts.default_variant);
    }
    res["reads"] = Value::Object(ops_out);

    // Q1 hop sweeps
    (ctx.log)("  q1 sweeps");
    let mut sweeps = serde_json::Map::new();
    s.set_deadline(Some(opts.sweep_limit));
    for v in &variants {
        s.set_graph_variant(v);
        for which in ["q1_paths", "q1_reach"] {
            let mut rows = Vec::new();
            let mut stopped: Option<Value> = None;
            for &h in &opts.hops {
                let ops: Vec<Op> = ds.params.categories.iter().map(|c| if which == "q1_paths" { Op::Q1Paths(*c, h) } else { Op::Q1Reach(*c, h) }).collect();
                let mut first = 0.0f64;
                let mut counts = Vec::new();
                let mut timed_out = false;
                for op in &ops {
                    match checked_call(ctx, s.as_mut(), op, &snap, &mut checks, which) {
                        Ok(dt) => {
                            first = first.max(dt);
                            counts.push(ctx.rc.digest(op, &snap, ds)?.rows);
                        }
                        Err(e) if is_timeout(&e) => {
                            timed_out = true;
                            break;
                        }
                        Err(e) => return Err(e),
                    }
                    if first > opts.sweep_limit.as_secs_f64() {
                        timed_out = true;
                        break;
                    }
                }
                if timed_out {
                    stopped = Some(json!({"at_hops": h, "reason": format!("a single call exceeded {} s", opts.sweep_limit.as_secs())}));
                    (ctx.log)(&format!("    {which}[{v}] stopped at {h} hops"));
                    break;
                }
                let st = match time_op(ctx, s.as_mut(), &ops, &snap, first) {
                    Ok((st, _)) => st,
                    Err(e) if is_timeout(&e) => {
                        stopped = Some(json!({"at_hops": h, "reason": format!("a timed call (after the correctness calls passed) exceeded {} s", opts.sweep_limit.as_secs())}));
                        (ctx.log)(&format!("    {which}[{v}] stopped at {h} hops (timed call)"));
                        break;
                    }
                    Err(e) => return Err(e),
                };
                (ctx.log)(&format!("    {which}[{v}] hops {h}: rows {:?} p50 {} ms", counts, st["p50_ms"]));
                rows.push(json!({"hops": h, "result_rows_per_category": counts, "result_rows_total": counts.iter().sum::<u64>(), "timing": st}));
            }
            sweeps.insert(format!("{which}[{v}]"), json!({"by_hops": rows, "stopped": stopped}));
        }
    }
    s.set_deadline(None);
    s.set_graph_variant(&opts.default_variant);
    res["q1_sweeps"] = Value::Object(sweeps);
    mem.insert("after_queries".into(), sampler.sample());

    // W2 pools
    (ctx.log)("  w2 pools");
    let mut w2 = serde_json::Map::new();
    let mut proj_updates: Vec<Value> = Vec::new();
    for (label, pool) in [("w2_1pct_main", &ds.w2_1pct), ("w2_10pct_main", &ds.w2_10pct), ("w2_1pct_branch", &ds.w2_branch)] {
        let mut times = Vec::new();
        for (i, c) in pool.iter().enumerate() {
            let t = Instant::now();
            s.w2_commit(c)?;
            let dt = t.elapsed().as_secs_f64();
            if i >= 5 {
                times.push(dt);
            }
            if let (Some(ps), true) = (s.projection_stats(), c.kind == CommitKind::Main) {
                proj_updates.push(json!({"pool": label, "commit_s": dt, "delta_fetch_s": ps.last_fetch_s, "delta_apply_s": ps.last_delta_s, "delta_edges": ps.last_delta_edges, "staleness_s": ps.staleness_s}));
            }
        }
        let mut st = stats(&times);
        st["rows_per_commit"] = json!(pool.iter().map(|c| c.row_count()).sum::<usize>() / pool.len().max(1));
        st["files_changed"] = json!(pool.first().map(|c| c.changed_files));
        w2.insert(label.into(), st);
    }
    {
        let mut times = Vec::new();
        for (i, (fc, mc)) in ds.w2_merge.iter().enumerate() {
            s.w2_commit(fc)?;
            let t = Instant::now();
            s.w2_commit(mc)?;
            let dt = t.elapsed().as_secs_f64();
            if i >= 5 {
                times.push(dt);
            }
            if let Some(ps) = s.projection_stats() {
                proj_updates.push(json!({"pool": "w2_merge", "commit_s": dt, "delta_fetch_s": ps.last_fetch_s, "delta_apply_s": ps.last_delta_s, "delta_edges": ps.last_delta_edges, "staleness_s": ps.staleness_s}));
            }
        }
        let mut st = stats(&times);
        st["rows_per_commit"] = json!(ds.w2_merge.iter().map(|c| c.1.row_count()).sum::<usize>() / ds.w2_merge.len().max(1));
        w2.insert("w2_merge".into(), st);
    }
    res["w2"] = Value::Object(w2);
    res["disk_after_w2"] = disk_json(&s.disk()?);
    if s.projection_stats().is_some() {
        let ok = s.projection_check_rebuild()?;
        checks.record("projection incremental == rebuild", ok == Some(true), json!({"result": ok}));
        let ps = s.projection_stats().unwrap();
        let col = |k: &str| -> Vec<f64> { proj_updates.iter().filter_map(|x| x[k].as_f64()).collect() };
        res["projection_incremental"] = json!({
            "equals_full_rebuild": ok,
            "updates": proj_updates.len(),
            "delta_fetch": stats(&col("delta_fetch_s")),
            "delta_apply": stats(&col("delta_apply_s")),
            "staleness": stats(&col("staleness_s")),
            "served_snapshot": ps.snapshot,
            "nodes": ps.nodes, "edges": ps.edges, "est_mb": mb(ps.est_bytes),
            "samples": proj_updates.iter().take(10).cloned().collect::<Vec<_>>(),
        });
        // build-on-demand cost (no projection for the snapshot): one full build of an old commit
        let t = Instant::now();
        s.q2_edge_diff(&ds.params.q2_pairs[0].1, &ds.params.q2_pairs[0].2)?;
        res["projection_on_demand_q2_edge_diff_s"] = json!(round3(t.elapsed().as_secs_f64()));
    }
    // post-write correctness at the new main heads
    (ctx.log)("  post-write correctness");
    let snap2 = ds.snap_after_w2.clone();
    ctx.rc.r.claim_watermark = max_claim(ds.w2_1pct.iter().chain(ds.w2_10pct.iter()).chain(ds.w2_branch.iter()).chain(ds.w2_merge.iter().flat_map(|(a, b)| [a, b])));
    for c in &ds.params.categories {
        checked_call(ctx, s.as_mut(), &Op::Q1Paths(*c, 6), &snap2, &mut checks, "post_w2 q1_paths 6")?;
    }
    checked_call(ctx, s.as_mut(), &Op::Q5, &snap2, &mut checks, "post_w2 q5")?;
    checked_call(ctx, s.as_mut(), &Op::Q3(ds.params.requirements[0]), &snap2, &mut checks, "post_w2 q3")?;
    for (_, a, b) in ds.params.q2_pairs.iter().take(2) {
        let _ = (a, b);
    }

    // W3
    (ctx.log)("  w3 / w4");
    {
        let ids = ctx.rc.r.snap_claim_ids(&snap2);
        let mut rng = Rng::new(ds.seed ^ 0x33);
        let mut times = Vec::new();
        for i in 0..(opts.warmup + opts.iters) {
            let c = ids[rng.below(ids.len())];
            let st = [Status::Verified, Status::Disputed, Status::Inferred][i % 3];
            let t = Instant::now();
            s.w3_status(c, st, 1_800_000_000 + i as i64)?;
            if i >= opts.warmup {
                times.push(t.elapsed().as_secs_f64());
            }
        }
        res["w3_status"] = stats(&times);
    }
    // W4
    {
        let mut w4 = serde_json::Map::new();
        let mut next_id: Id = 9_000_000_000;
        for (label, size) in [("1KB", 1024usize), ("100KB", 100 * 1024), ("1MB", 1 << 20), ("10MB", 10 << 20)] {
            let mut times = Vec::new();
            for i in 0..(opts.warmup + opts.iters) {
                next_id += 100;
                let run = Run { id: next_id, repo_id: 1, commit_id: ds.snap_hist[0], started_at: 1_900_000_000, tool_versions: "{}".into() };
                let calls: Vec<LlmCall> = (0..10).map(|k| LlmCall { id: next_id + k, run_id: next_id, model: "model-a", tokens_in: 1000, tokens_out: 200, cost: 6000, ms: 900 }).collect();
                let blob = Blob { id: next_id, size, seed: next_id as u64 };
                let t = Instant::now();
                s.w4_append(&run, &calls, &blob)?;
                if i >= opts.warmup {
                    times.push(t.elapsed().as_secs_f64());
                }
            }
            w4.insert(label.into(), stats(&times));
        }
        res["w4_append"] = Value::Object(w4);
    }
    mem.insert("after_writes".into(), sampler.sample());

    // D2 and D3
    if !opts.skip_d2 {
        (ctx.log)("  D2");
        res["d2"] = d2(ctx, s.as_mut(), sqlite_path)?;
    }
    if !opts.skip_d3 {
        (ctx.log)("  D3");
        res["d3"] = d3(ctx, s.as_mut())?;
    }
    mem.insert("after_concurrency".into(), sampler.sample());
    res["engine_memory_mb"] = json!(s.engine_memory().map(mb));
    res["disk_final"] = disk_json(&s.disk()?);

    // cold start
    (ctx.log)("  cold start");
    s.shutdown()?;
    let t = Instant::now();
    s.restart()?;
    let up = t.elapsed().as_secs_f64();
    s.q3_requirement(ds.params.requirements[0], &ds.snap_after_w2)?;
    let q3 = t.elapsed().as_secs_f64();
    let mut cold = json!({"start_s": round3(up), "start_plus_first_q3_s": round3(q3), "note": "OS page cache is warm (no privileges to drop it); process-level cold start only"});
    if s.projection_stats().is_some() {
        let t = Instant::now();
        s.serve_snapshot(&ds.snap_after_w2)?;
        s.q1_paths(ds.params.categories[0], 6, &ds.snap_after_w2)?;
        cold["projection_build_plus_first_q1_s"] = json!(round3(t.elapsed().as_secs_f64()));
    }
    res["cold_start"] = cold;
    sampler.set_pids(s.server_pids());
    mem.insert("after_cold_start".into(), sampler.sample());
    mem.insert("peak_total_mb".into(), json!(sampler.peak_mb()));
    sampler.stop();
    res["memory"] = Value::Object(mem);
    res["info"] = serde_json::to_value(s.info())?;
    if let Some(ps) = s.projection_stats() {
        res["projection_counters"] = json!({"fallbacks_to_sql": ps.fallbacks, "on_demand_builds": ps.on_demand_builds});
    }
    res["correctness"] = json!({"checks": checks.total, "failed": checks.failed.len(), "passed": checks.failed.is_empty(), "failures": checks.failed});
    Ok(res)
}

fn max_claim<'a>(it: impl Iterator<Item = &'a CommitWrite>) -> Id {
    it.flat_map(|c| c.claims.iter().map(|x| x.id)).max().unwrap_or(0)
}

fn disk_json(d: &DiskReport) -> Value {
    let total: u64 = d.tables.iter().map(|t| t.1 + t.2).sum();
    let manifest: u64 = d.tables.iter().filter(|t| ["commit_unit", "manifest_full", "manifest_delta"].contains(&t.0.as_str())).map(|t| t.1 + t.2).sum();
    json!({
        "dir_mb": mb(d.dir_bytes),
        "tables_and_indexes_mb": mb(total),
        "manifest_mb": mb(manifest),
        "manifest_share": if total > 0 { round3(manifest as f64 / total as f64) } else { 0.0 },
        "tables": d.tables.iter().map(|(t, tb, ib, n)| json!({"table": t, "table_mb": mb(*tb), "index_mb": mb(*ib), "rows": n})).collect::<Vec<_>>(),
    })
}

// ---------------------------------------------------------------- concurrency

#[derive(Default)]
struct Lat {
    by_op: BTreeMap<String, Vec<f64>>,
    errors: BTreeMap<String, u64>,
    /// (op, start in ms since the Unix epoch, duration s): lets a parent keep only the calls
    /// that overlapped its writer.
    trace: Vec<(String, f64, f64)>,
}
fn epoch_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3
}
impl Lat {
    fn json(&self) -> Value {
        let all: Vec<f64> = self.by_op.values().flatten().cloned().collect();
        json!({"all": stats(&all), "by_op": self.by_op.iter().map(|(k, v)| (k.clone(), stats(v))).collect::<BTreeMap<_, _>>(), "errors": self.errors})
    }
}

fn reader_loop(mut s: Box<dyn Store>, ds: Arc<ReaderParams>, snap: Arc<Mutex<Vec<Id>>>, stop: Arc<AtomicBool>, seed: u64, max_ops: usize) -> Lat {
    let mut lat = Lat::default();
    let mut rng = Rng::new(seed);
    let mut i = 0;
    while !stop.load(Ordering::Relaxed) && i < max_ops {
        let sn = snap.lock().unwrap().clone();
        let started = epoch_ms();
        let (name, r) = match i % 3 {
            0 => {
                let req = *rng.pick(&ds.requirements);
                let t = Instant::now();
                ("q3", s.q3_requirement(req, &sn).map(|_| t.elapsed()))
            }
            1 => {
                let c = *rng.pick(&ds.categories);
                let t = Instant::now();
                ("q1_paths_6", s.q1_paths(c, 6, &sn).map(|_| t.elapsed()))
            }
            _ => {
                let e = *rng.pick(&ds.entities);
                let t = Instant::now();
                ("q6_neighbourhood", s.q6_neighbourhood(e, &sn).map(|_| t.elapsed()))
            }
        };
        match r {
            Ok(d) => {
                lat.by_op.entry(name.into()).or_default().push(d.as_secs_f64());
                lat.trace.push((name.into(), started, d.as_secs_f64()));
            }
            Err(e) => *lat.errors.entry(short_err(&e)).or_default() += 1,
        }
        i += 1;
    }
    lat
}

fn short_err(e: &anyhow::Error) -> String {
    let s = format!("{e:#}");
    s.chars().take(120).collect()
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ReaderParams {
    pub requirements: Vec<Id>,
    pub categories: Vec<Id>,
    pub entities: Vec<Id>,
}

fn merge(into: &mut Lat, l: Lat) {
    into.trace.extend(l.trace);
    for (k, v) in l.by_op {
        into.by_op.entry(k).or_default().extend(v);
    }
    for (k, v) in l.errors {
        *into.errors.entry(k).or_default() += v;
    }
}

/// Run a write with retries on transient errors (SQLite busy, serialization failures).
fn write_retry(s: &mut dyn Store, c: &CommitWrite, errors: &mut BTreeMap<String, u64>) -> Result<()> {
    for attempt in 0..20 {
        match s.w2_commit(c) {
            Ok(()) => return Ok(()),
            Err(e) => {
                *errors.entry(short_err(&e)).or_default() += 1;
                if attempt == 19 {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    unreachable!()
}

fn d2(ctx: &mut Ctx, s: &mut dyn Store, sqlite_path: Option<&Path>) -> Result<Value> {
    let ds = ctx.ds;
    let params = Arc::new(ReaderParams { requirements: ds.params.requirements.clone(), categories: ds.params.categories.clone(), entities: ds.params.entities.clone() });
    let snap = Arc::new(Mutex::new(ds.snap_after_w2.clone()));
    // idle baseline
    let mut base = Lat::default();
    {
        let stop = Arc::new(AtomicBool::new(false));
        let hs: Vec<_> = (0..4)
            .map(|i| {
                let r = s.connect().unwrap();
                let (p, sn, st) = (params.clone(), snap.clone(), stop.clone());
                std::thread::spawn(move || reader_loop(r, p, sn, st, 100 + i, 60))
            })
            .collect();
        for h in hs {
            merge(&mut base, h.join().unwrap());
        }
    }
    // active: one writer, four readers (plus a second-process reader for SQLite)
    let stop = Arc::new(AtomicBool::new(false));
    let hs: Vec<_> = (0..4)
        .map(|i| {
            let r = s.connect().unwrap();
            let (p, sn, st) = (params.clone(), snap.clone(), stop.clone());
            std::thread::spawn(move || reader_loop(r, p, sn, st, 200 + i, usize::MAX))
        })
        .collect();
    let child = match sqlite_path {
        Some(p) => {
            let pf = ctx.opts.root.join("data").join("reader-params.json");
            std::fs::write(&pf, serde_json::to_string(&(params.as_ref(), &ds.snap_after_w2))?)?;
            Some(std::process::Command::new(std::env::current_exe()?).args(["reader-proc", "--db", &p.display().to_string(), "--params", &pf.display().to_string(), "--secs", &ctx.opts.d2_secs.to_string()]).stdout(std::process::Stdio::piped()).spawn()?)
        }
        None => None,
    };
    if child.is_some() {
        std::thread::sleep(Duration::from_millis(500)); // let the second process open and warm up
    }
    let mut werr = BTreeMap::new();
    let mut wtimes = Vec::new();
    let w_start = epoch_ms();
    let t0 = Instant::now();
    let mut written = 0;
    for c in &ds.d2 {
        if t0.elapsed().as_secs() >= ctx.opts.d2_secs {
            break;
        }
        let t = Instant::now();
        write_retry(s, c, &mut werr)?;
        wtimes.push(t.elapsed().as_secs_f64());
        let mut sn = snap.lock().unwrap();
        sn[0] = c.commit.id;
        written += 1;
    }
    let wall = t0.elapsed().as_secs_f64();
    let w_end = epoch_ms();
    stop.store(true, Ordering::Relaxed);
    let mut active = Lat::default();
    for h in hs {
        merge(&mut active, h.join().unwrap());
    }
    let second = match child {
        Some(c) => {
            let out = c.wait_with_output()?;
            match serde_json::from_slice::<Value>(&out.stdout) {
                Ok(v) => {
                    // keep only calls that started while the writer was running
                    let trace: Vec<(String, f64, f64)> = serde_json::from_value(v["trace"].clone()).unwrap_or_default();
                    let during: Vec<f64> = trace.iter().filter(|t| t.1 >= w_start && t.1 <= w_end).map(|t| t.2).collect();
                    let outside: Vec<f64> = trace.iter().filter(|t| t.1 < w_start || t.1 > w_end).map(|t| t.2).collect();
                    json!({"pid": v["pid"], "snapshot": v["snapshot"], "during_writes": stats(&during), "outside_writes": stats(&outside), "errors": v["reader"]["errors"]})
                }
                Err(e) => json!({"error": e.to_string(), "stdout": String::from_utf8_lossy(&out.stdout)}),
            }
        }
        None => Value::Null,
    };
    Ok(json!({
        "readers": 4,
        "reader_snapshot": "latest main head published by the writer after each commit",
        "idle_baseline": base.json(),
        "during_writes": active.json(),
        "writer": {"commits": written, "wall_s": round3(wall), "commits_per_s": round3(written as f64 / wall), "commit": stats(&wtimes), "errors_retried": werr},
        "second_process_reader": second,
    }))
}

fn d3(ctx: &mut Ctx, s: &mut dyn Store) -> Result<Value> {
    let ds = ctx.ds;
    let params = Arc::new(ReaderParams { requirements: ds.params.requirements.clone(), categories: ds.params.categories.clone(), entities: ds.params.entities.clone() });
    let snap = Arc::new(Mutex::new(ds.snap_after_w2.clone()));
    let mut out = Vec::new();
    for (k, analyses) in &ds.d3 {
        let stop = Arc::new(AtomicBool::new(false));
        let readers: Vec<_> = (0..8)
            .map(|i| {
                let r = s.connect().unwrap();
                let (p, sn, st) = (params.clone(), snap.clone(), stop.clone());
                std::thread::spawn(move || reader_loop(r, p, sn, st, 300 + i, usize::MAX))
            })
            .collect();
        let t0 = Instant::now();
        let writers: Vec<_> = analyses
            .iter()
            .map(|chain| {
                let mut w = s.connect().unwrap();
                let chain = chain.clone();
                std::thread::spawn(move || {
                    let mut errs = BTreeMap::new();
                    let mut ok = 0u64;
                    let mut fatal = None;
                    for c in &chain {
                        match write_retry(w.as_mut(), c, &mut errs) {
                            Ok(()) => ok += 1,
                            Err(e) => {
                                fatal = Some(short_err(&e));
                                break;
                            }
                        }
                    }
                    (ok, errs, fatal)
                })
            })
            .collect();
        let mut commits = 0;
        let mut errs: BTreeMap<String, u64> = BTreeMap::new();
        let mut fatal = Vec::new();
        for w in writers {
            let (ok, e, f) = w.join().unwrap();
            commits += ok;
            for (k, v) in e {
                *errs.entry(k).or_default() += v;
            }
            if let Some(f) = f {
                fatal.push(f);
            }
        }
        let wall = t0.elapsed().as_secs_f64();
        stop.store(true, Ordering::Relaxed);
        let mut lat = Lat::default();
        for r in readers {
            merge(&mut lat, r.join().unwrap());
        }
        (ctx.log)(&format!("    D3 k={k}: {commits} commits in {wall:.2}s"));
        out.push(json!({"analyses": k, "commits": commits, "wall_s": round3(wall), "commits_per_s": round3(commits as f64 / wall), "writer_errors_retried": errs, "writer_failures": fatal, "readers": 8, "reader": lat.json()}));
    }
    Ok(json!(out))
}

/// Entry point of the `reader-proc` subcommand: a reader in a second OS process (SQLite only).
#[cfg(feature = "sqlite")]
pub fn reader_proc(db: &Path, params: &Path, secs: u64) -> Result<()> {
    let (p, snap): (ReaderParams, Vec<Id>) = serde_json::from_str(&std::fs::read_to_string(params)?)?;
    let s = crate::backends::sqlite::SqliteStore::open(db.to_path_buf(), crate::backends::Manifest::Flat, "sqlite-reader-proc")?;
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(secs));
        st.store(true, Ordering::Relaxed);
    });
    let lat = reader_loop(Box::new(s), Arc::new(p), Arc::new(Mutex::new(snap)), stop, 999, usize::MAX);
    println!("{}", serde_json::to_string(&json!({"pid": std::process::id(), "snapshot": "fixed (main heads before D2)", "reader": lat.json(), "trace": lat.trace}))?);
    Ok(())
}
