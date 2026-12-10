//! E3 in-process phases P1–P6 for one candidate, one dataset, one repetition, and the fixture
//! that the process tests (CLI, crash, cold start) clone.

use super::*;
use crate::with_rec;
use crate::backends::projected::UpdateEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

/// Minimum verified write-window graph answers per process class in D2 (G1).
pub const MIN_VERIFIED: usize = 20;

pub struct RunOpts {
    pub out: PathBuf,
    pub size: String,
    pub seed: u64,
    pub cand: Cand,
    pub rep: usize,
    pub d2_secs: f64,
    pub d2_idle_secs: f64,
    pub d3: bool,
    pub d3_secs: f64,
    /// minimum during-write samples per in-process reader (D2 validity)
    pub min_reader_samples: usize,
    pub keep: bool,
}

struct Phase<'a> {
    ds: &'a Dataset,
    o: Oracle,
    tr: Tracker,
    checks: Vec<Value>,
    failures: Vec<String>,
}

impl Phase<'_> {
    fn check(&mut self, what: &str, ok: bool, detail: Value) {
        if !ok {
            self.failures.push(format!("{what}: {detail}"));
        }
        self.checks.push(json!({"check": what, "ok": ok, "detail": detail}));
    }
}

pub fn store_name(o: &RunOpts) -> String {
    format!("run-{}-{}-{}-r{}", o.cand.short(), o.cand.sync_arg(), o.size, o.rep)
}

pub fn run(o: &RunOpts) -> Result<Value> {
    let t = Instant::now();
    let ds = Arc::new(load_dataset(&o.size, o.seed, o.d3)?);
    let gen_s = t.elapsed().as_secs_f64();
    let name = store_name(o);
    let mut res = json!({"protocol": "E3", "candidate": o.cand.label(), "size": o.size, "seed": o.seed, "rep": o.rep, "gen_s": gen_s, "env": env_meta()});
    let r = with_rec!(o.cand, &name, true, |rec, open| {
        res["open"] = open;
        let mut p = ProjectedStore::new(rec, "petgraph", &o.cand.label());
        let r = phases(o, &ds, &mut p, &mut res);
        if !o.keep {
            let _ = p.destroy();
        }
        r
    });
    if let Err(e) = r {
        res["error"] = json!(format!("{e:#}"));
    }
    let tag = if o.size == "R" { "calcom".to_string() } else { o.size.clone() };
    let path = o.out.join("raw").join(format!("{tag}-{}-{}-rep{}.json", o.cand.short(), o.cand.sync_arg(), o.rep));
    write_json(&path, &res)?;
    eprintln!("E3 run written to {}", path.display());
    Ok(res)
}

fn bucket(n: usize) -> &'static str {
    match n {
        0..=2 => "files<=2",
        3..=10 => "files 3-10",
        11..=100 => "files 11-100",
        _ => "files>100",
    }
}

/// P1: W1 and the history; refs written from the tracker; the projection served on `main`.
pub fn load_history<R: RecordStore>(ds: &Dataset, p: &mut ProjectedStore<R>, ph_o: &mut Oracle, tr: &mut Tracker) -> Result<Value> {
    let ls = p.w1_bulk_load(&ds.initial)?;
    for c in &ds.initial.commits {
        tr.wrote(c);
    }
    let mut by: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let th = Instant::now();
    for c in &ds.history {
        let t = Instant::now();
        p.w2_commit(c)?;
        by.entry(bucket(c.changed_files)).or_default().push(t.elapsed().as_secs_f64());
        tr.wrote(c);
        ph_o.wrote(c);
    }
    let hist_s = th.elapsed().as_secs_f64();
    let analyze_s = p.analyze()?;
    // the main ref of every repository is the history's main head (real data: the real head)
    for (i, r) in tr.repos.clone().iter().enumerate() {
        tr.set(*r, "main", ds.snap_hist[i]);
    }
    for ((repo, name), head) in tr.refs.clone() {
        p.rec().ref_set(repo, &name, head)?;
    }
    let tb = Instant::now();
    let main = tr.main();
    p.serve_refs(&main, &vec!["main".to_string(); main.len()])?;
    Ok(json!({
        "w1": {"rows": ls.rows, "time_to_usable_s": ls.total_s},
        "history": {"commits": ds.history.len(), "total_s": hist_s, "analyze_s": analyze_s,
            "by_files_changed": by.iter().map(|(k, v)| (k.to_string(), stats_raw(v))).collect::<BTreeMap<_, _>>()},
        "projection_build_s": tb.elapsed().as_secs_f64(),
        "projection_est_bytes": p.est_bytes(),
    }))
}

fn phases<R: RecordStore>(o: &RunOpts, ds: &Arc<Dataset>, p: &mut ProjectedStore<R>, res: &mut Value) -> Result<()> {
    let mut ph = Phase { ds, o: Oracle::new(ds), tr: Tracker::new(&ds.params.repos), checks: vec![], failures: vec![] };
    res["settings_main"] = json!(p.rec().effective_settings()?);
    // P1
    eprintln!("P1 load + history");
    res["p1"] = load_history(ds, p, &mut ph.o, &mut ph.tr)?;
    res["checkpoint_after_p1"] = json!(p.rec().checkpoint()?);
    let main = ph.tr.main();
    let c = p.check_against(&main)?;
    ph.check("p1 rebuild equality", c["ok"] == json!(true), c);

    // P2 timed reads at the served heads
    eprintln!("P2 reads");
    let pr = &ds.params;
    let mut cells: Vec<(&str, Vec<Op>, bool)> = vec![
        ("q1_paths_6", pr.categories.iter().map(|c| Op::Q1Paths(*c, 6)).collect(), true),
        ("q1_paths_12", pr.categories.iter().map(|c| Op::Q1Paths(*c, 12)).collect(), true),
        ("q1_reach_12", pr.categories.iter().map(|c| Op::Q1Reach(*c, 12)).collect(), true),
        ("q3_requirement", pr.requirements.iter().map(|r| Op::Q3(*r)).collect(), true),
        ("q4_affected", pr.paths.iter().map(|x| Op::Q4(x.clone())).collect(), true),
        ("q5_any_leak", vec![Op::Q5], true),
        ("q6_neighbourhood", pr.entities.iter().map(|e| Op::Q6N(*e)).collect(), true),
        ("q7_run_diff", pr.run_pairs.iter().map(|(a, b)| Op::Q7(*a, *b)).collect(), true),
        ("q6_export", vec![Op::Q6E], true),
    ];
    let bh: Vec<Op> = pr.q2_pairs.iter().enumerate().filter(|(_, x)| x.0 == "branch_heads").map(|(i, _)| Op::Q2Edge(i)).collect();
    let mut reads = serde_json::Map::new();
    if !bh.is_empty() {
        cells.push(("q2_edge_diff_branch_heads", bh, false));
    } else if o.size == "R" {
        // declared not applicable before the runs (protocol section 5): Cal.com's history has no
        // branch-head pair
        reads.insert("q2_edge_diff_branch_heads".into(), json!({"not_applicable": "no branch-head pair in the Cal.com dataset (protocol section 5)"}));
    } else {
        ph.failures.push("p2: the registered q2_edge_diff_branch_heads cell cannot be produced".into());
    }
    for (label, ops, served) in &cells {
        let v = cell(p, &mut ph.o, ds, ops, &main, *served, WARMUP, TIMED);
        eprintln!("  {label}: p50 {:?} p95 {:?} failed {}", v["p50_s"], v["p95_s"], v["failed"]);
        if v["failed"] == json!(true) {
            ph.failures.push(format!("p2 {label}"));
        }
        reads.insert(label.to_string(), v);
    }
    // the export's content, checked once, untimed
    {
        let mut h = crate::model::ExportHasher::default();
        p.q6_export(&main, &mut |r| h.push(r))?;
        let want = ph.o.digest(&Op::Q6E, &main, ds)?;
        ph.check("p2 q6_export content", h.digest() == want, json!({}));
    }
    res["p2_reads"] = Value::Object(reads);

    // P3 W2 pools with event binding and the delta-size oracle
    eprintln!("P3 W2 pools");
    let mut w2 = serde_json::Map::new();
    let mut all_events: Vec<Value> = vec![];
    let pools: Vec<(&str, Vec<(&CommitWrite, bool)>)> = vec![
        ("w2_1pct_main", ds.w2_1pct.iter().map(|c| (c, true)).collect()),
        ("w2_10pct_main", ds.w2_10pct.iter().map(|c| (c, true)).collect()),
        ("w2_1pct_branch", ds.w2_branch.iter().map(|c| (c, true)).collect()),
        ("w2_merge", ds.w2_merge.iter().flat_map(|(f, m)| [(f, false), (m, true)]).collect()),
    ];
    for (label, pool) in pools {
        let mut times = vec![];
        let mut retries = 0;
        for (i, (c, timed)) in pool.iter().enumerate() {
            let old = ph.tr.get(c.commit.repo_id, &c.ref_name);
            let served_move = c.ref_name == "main";
            let g0 = p.generation();
            let t = Instant::now();
            let ok = write_ref(p, c, old, &mut retries)?;
            let dt = t.elapsed().as_secs_f64();
            if !ok {
                bail!("unexpected ref conflict writing {}", c.commit.id);
            }
            ph.tr.wrote(c);
            ph.o.wrote(c);
            if *timed && i >= 5 {
                times.push(dt);
            }
            let evs = p.drain_events();
            let bound = check_events(&ph.o, &evs, served_move, old, c.commit.id, g0, p.generation());
            if !bound.0 {
                ph.check(&format!("p3 {label} update event"), false, bound.1.clone());
            }
            all_events.extend(evs.iter().map(|e| json!(e)));
        }
        let mut st = stats_raw(&times);
        st["retries"] = json!(retries);
        w2.insert(label.into(), st);
        let main = ph.tr.main();
        let c = p.check_against(&main)?;
        ph.check(&format!("p3 rebuild equality after {label}"), c["ok"] == json!(true), c);
    }
    res["p3_w2"] = Value::Object(w2);
    res["p3_update_events"] = json!(all_events);
    res["checkpoint_after_p3"] = json!(p.rec().checkpoint()?);

    // P4 post-W2 correctness at the tracker's heads
    eprintln!("P4 post-W2 reads");
    let main = ph.tr.main();
    let mut ops: Vec<Op> = pr.categories.iter().map(|c| Op::Q1Paths(*c, 6)).collect();
    ops.push(Op::Q5);
    ops.extend(pr.entities.iter().map(|e| Op::Q6N(*e)));
    ops.extend(pr.paths.iter().map(|x| Op::Q4(x.clone())));
    ops.extend(pr.requirements.iter().map(|r| Op::Q3(*r)));
    let v = cell(p, &mut ph.o, ds, &ops, &main, true, 0, ops.len());
    ph.check("p4 post-W2 reads", v["failed"] == json!(false), json!({"mismatches": v["mismatches"], "hit_violations": v["hit_violations"], "errors": v["errors"]}));

    // P5 D2
    eprintln!("P5 D2");
    let d2 = concurrent(o, ds, p, &mut ph, &ds.d2, 1, o.d2_secs, Some(o.d2_idle_secs), 4, true, None)?;
    if d2["failed"] != json!(false) {
        ph.failures.push("p5 d2: reader errors, wrong sampled results or a failed second-process reader".into());
    }
    if d2["valid"] != json!(true) {
        res["invalid"] = json!(["p5 d2 window invalid (benchmark defect, S3)"]);
    }
    res["p5_d2"] = d2;
    res["checkpoint_after_p5"] = json!(p.rec().checkpoint()?);
    let main = ph.tr.main();
    let c = p.check_against(&main)?;
    ph.check("p5 rebuild equality after D2", c["ok"] == json!(true), c);

    // P6 D3 (cut first; only with --d3)
    if o.d3 {
        eprintln!("P6 D3");
        let mut wins = vec![];
        for (k, chains) in &ds.d3 {
            let v = concurrent_d3(o, ds, p, &mut ph, *k, chains)?;
            wins.push(v);
            res["checkpoint_d3"] = json!(p.rec().checkpoint()?);
        }
        res["p6_d3"] = json!(wins);
        let main = ph.tr.main();
        let c = p.check_against(&main)?;
        ph.check("p6 rebuild equality after D3", c["ok"] == json!(true), c);
    }

    res["wal_bytes_final"] = json!(p.rec().wal_bytes()?);
    res["disk_final_bytes"] = json!(p.rec().disk().map(|d| d.dir_bytes).unwrap_or(0));
    res["projection_est_bytes_final"] = json!(p.est_bytes());
    res["projection_counters"] = json!(p.counters());
    res["checks"] = json!(ph.checks);
    res["failures"] = json!(ph.failures);
    res["g1_pass"] = json!(ph.failures.is_empty());
    Ok(())
}

/// One served-ref move must produce exactly one event bound to (old, new) whose delta sizes
/// equal the reference's; any other commit must produce none.
/// The build generation must not change across the write: an incremental update, never a
/// full rebuild, even one that reports plausible delta sizes.
pub fn check_events(o: &Oracle, evs: &[UpdateEvent], served_move: bool, old: Option<Id>, new: Id, gen_before: u64, gen_after: u64) -> (bool, Value) {
    if gen_after != gen_before {
        return (false, json!({"rebuilt": true, "gen_before": gen_before, "gen_after": gen_after, "commit": new}));
    }
    if !served_move {
        return (evs.is_empty(), json!({"unexpected_events": evs.len(), "commit": new}));
    }
    let Some(old) = old else { return (false, json!({"no old head": new})) };
    if evs.len() != 1 {
        return (false, json!({"events": evs.len(), "commit": new}));
    }
    let e = &evs[0];
    let (rm, add) = o.delta_counts(old, new);
    let ok = e.old_head == old && e.new_head == new && e.removed as usize == rm && e.added as usize == add && e.generation == gen_before;
    (ok, json!({"event": e, "want_old": old, "want_new": new, "want_removed": rm, "want_added": add}))
}

// ---------------------------------------------------------------- D2 / D3

#[derive(Default)]
struct ReaderLog {
    /// (op, start epoch ms, duration s)
    calls: Vec<(String, f64, f64)>,
    errors: Vec<String>,
    /// sampled (op, snapshot, digest) for graph reads, verified after the phase
    samples: Vec<(Op, Vec<Id>, Digest, f64)>,
    hits: u64,
    graph_calls: u64,
    fallbacks: u64,
}

fn reader_ops(ds: &Dataset) -> Vec<Op> {
    let p = &ds.params;
    let mut v = vec![];
    for i in 0..10 {
        v.push(Op::Q3(p.requirements[i % p.requirements.len()]));
        v.push(Op::Q1Paths(p.categories[i % p.categories.len()], 6));
        v.push(Op::Q6N(p.entities[i % p.entities.len()]));
    }
    v
}

/// A reader thread: the same mix (Q3, Q1 paths 6, Q6 neighbourhood) always at the latest served
/// heads (empty snapshot), every call timed through materialisation.
fn reader<R: RecordStore>(mut s: ProjectedStore<R>, ds: Arc<Dataset>, ready: Arc<Barrier>, stop: Arc<AtomicBool>, fixed_snap: Option<Vec<Id>>) -> ReaderLog {
    let ops = reader_ops(&ds);
    let mut log = ReaderLog::default();
    // the original D3 defect: a snapshot fixed before the phase (for the negative control)
    let snap: Vec<Id> = fixed_snap.unwrap_or_default();
    let _ = call_raw(&mut s, &ops[1], &snap, &ds);
    ready.wait();
    let mut i = 0usize;
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let op = &ops[i % ops.len()];
        let (h0, f0) = s.local_counters();
        let start = epoch_ms();
        let t = Instant::now();
        let r = call_raw(&mut s, op, &snap, &ds);
        let dt = t.elapsed().as_secs_f64();
        let (h1, f1) = s.local_counters();
        match r {
            Ok(out) => {
                log.calls.push((format!("{op:?}").split('(').next().unwrap().to_string(), start, dt));
                if is_graph(op) {
                    log.graph_calls += 1;
                    log.hits += h1.saturating_sub(h0).min(1);
                    log.fallbacks += f1.saturating_sub(f0).min(1);
                    if i % 7 == 1 && log.samples.len() < 40 {
                        if let Some(d) = out.digest() {
                            log.samples.push((op.clone(), s.last_snap.clone(), d, start));
                        }
                    }
                }
            }
            Err(e) => log.errors.push(format!("{e:#}").chars().take(160).collect()),
        }
        i += 1;
    }
    log
}

fn summarise(logs: &[ReaderLog], w: Option<(f64, f64)>) -> Value {
    let mut per = vec![];
    let mut all = vec![];
    for l in logs {
        let v: Vec<f64> = l.calls.iter().filter(|c| w.is_none_or(|(a, b)| c.1 >= a && c.1 <= b)).map(|c| c.2).collect();
        per.push(v.len());
        all.extend(v);
    }
    let mut st = stats_raw(&all);
    st["samples_per_reader"] = json!(per);
    st["errors"] = json!(logs.iter().map(|l| l.errors.len()).sum::<usize>());
    st["graph_calls"] = json!(logs.iter().map(|l| l.graph_calls).sum::<u64>());
    st["projection_hits"] = json!(logs.iter().map(|l| l.hits).sum::<u64>());
    st["fallbacks"] = json!(logs.iter().map(|l| l.fallbacks).sum::<u64>());
    st
}

/// D2: `readers` in-process readers plus one second-process reader; an idle baseline with the
/// same mix; then one writer advancing `main` through a chain long enough for the window.
#[allow(clippy::too_many_arguments)]
fn concurrent<R: RecordStore>(o: &RunOpts, ds: &Arc<Dataset>, p: &mut ProjectedStore<R>, ph: &mut Phase, chain: &[CommitWrite], _k: usize, secs: f64, idle_secs: Option<f64>, readers: usize, second_process: bool, fixed_snap: Option<Vec<Id>>) -> Result<Value> {
    let dsa = ds.clone();
    let mut out = json!({"window_s": secs, "readers": readers, "chain": chain.len()});
    // the second-process reader (SQL; its own process class) runs through the idle baseline
    // and the write window, so both see the same reader mix
    let mut child = None;
    if second_process {
        let main = ph.tr.main();
        let params = o.out.join("tmp").join(format!("reader-{}.json", store_name(o)));
        write_json(&params, &json!({"snap": main, "repo": ds.params.repos[0], "requirements": ds.params.requirements, "categories": ds.params.categories, "entities": ds.params.entities}))?;
        let total = secs + idle_secs.unwrap_or(0.0) + 3.0;
        child = Some(super::procs::spawn_child(&["reader", "--cand", o.cand.short(), "--sync", o.cand.sync_arg(), "--store", &store_name(o), "--params", &params.display().to_string(), "--secs", &format!("{total}")])?);
        super::procs::wait_line(child.as_mut().unwrap(), "READY", 120.0)?;
        super::procs::send(child.as_mut().unwrap(), "GO")?;
    }
    let mut idle_window = None;
    // idle baseline
    if let Some(idle) = idle_secs {
        let ready = Arc::new(Barrier::new(readers + 1));
        let stop = Arc::new(AtomicBool::new(false));
        let hs: Vec<_> = (0..readers)
            .map(|_| {
                let s = p.connect_typed().unwrap();
                let (d, r, st, fs) = (dsa.clone(), ready.clone(), stop.clone(), fixed_snap.clone());
                std::thread::spawn(move || reader(s, d, r, st, fs.clone()))
            })
            .collect();
        ready.wait();
        let i_start = epoch_ms();
        std::thread::sleep(Duration::from_secs_f64(idle));
        idle_window = Some((i_start, epoch_ms()));
        stop.store(true, Ordering::Relaxed);
        let logs: Vec<ReaderLog> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        out["idle"] = summarise(&logs, None);
    }
    let ready = Arc::new(Barrier::new(readers + 1));
    let stop = Arc::new(AtomicBool::new(false));
    let hs: Vec<_> = (0..readers)
        .map(|_| {
            let s = p.connect_typed().unwrap();
            let (d, r, st, fs) = (dsa.clone(), ready.clone(), stop.clone(), fixed_snap.clone());
            std::thread::spawn(move || reader(s, d, r, st, fs.clone()))
        })
        .collect();
    let mut settings_reader = p.connect_typed()?;
    out["settings_reader_connection"] = json!(settings_reader.rec().effective_settings()?);
    ready.wait();
    let w_start = epoch_ms();
    let t0 = Instant::now();
    let mut times = vec![];
    let mut written = 0usize;
    let mut retries = 0u64;
    let mut write_errors = vec![];
    for c in chain {
        if t0.elapsed().as_secs_f64() >= secs {
            break;
        }
        let old = ph.tr.get(c.commit.repo_id, &c.ref_name);
        let t = Instant::now();
        match write_ref(p, c, old, &mut retries) {
            Ok(true) => {
                times.push(t.elapsed().as_secs_f64());
                ph.tr.wrote(c);
                ph.o.wrote(c);
                written += 1;
            }
            Ok(false) => write_errors.push(format!("conflict on {}", c.commit.id)),
            Err(e) => {
                write_errors.push(format!("{e:#}"));
                break;
            }
        }
    }
    let wall = t0.elapsed().as_secs_f64();
    let w_end = epoch_ms();
    stop.store(true, Ordering::Relaxed);
    let logs: Vec<ReaderLog> = hs.into_iter().map(|h| h.join().unwrap()).collect();
    let exhausted = written == chain.len();
    let evs = p.drain_events();
    let bound = evs.len() == written && evs.iter().zip(chain.iter()).all(|(e, c)| e.new_head == c.commit.id);
    ph.check("d2 update events bound to the chain", bound, json!({"events": evs.len(), "written": written}));
    let st = summarise(&logs, Some((w_start, w_end)));
    let per: Vec<usize> = serde_json::from_value(st["samples_per_reader"].clone()).unwrap_or_default();
    let enough = per.iter().all(|n| *n >= o.min_reader_samples);
    let graph = st["graph_calls"].as_u64().unwrap_or(0);
    let hits = st["projection_hits"].as_u64().unwrap_or(0);
    let hit_share = if graph > 0 { hits as f64 / graph as f64 } else { 0.0 };
    // verify sampled graph results outside timing
    let mut bad = 0;
    let mut checked = 0;
    for l in &logs {
        for (op, snap, d, start) in &l.samples {
            // only answers given during the write window count
            if *start < w_start || *start > w_end {
                continue;
            }
            checked += 1;
            if ph.o.digest(op, snap, ds).ok().as_ref() != Some(d) {
                bad += 1;
            }
        }
    }
    let errors = st["errors"].as_u64().unwrap_or(0) as usize + write_errors.len();
    out["during_writes"] = st;
    out["writer"] = json!({"commits": written, "wall_s": wall, "commits_per_s": written as f64 / wall, "commit": stats_raw(&times), "retries": retries, "errors": write_errors});
    out["validity"] = json!({"chain_exhausted": exhausted, "window_covered": wall >= secs * 0.99, "min_samples_per_reader": o.min_reader_samples, "enough_samples": enough, "projection_hit_share": hit_share, "sampled_results_checked": checked, "sampled_results_wrong": bad});
    let mut ext_failed = false;
    if let Some(c) = child {
        let (v, f) = super::procs::collect_reader(c, idle_window, (w_start, w_end), &mut ph.o, ds)?;
        out["second_process_reader"] = v;
        ext_failed = f;
    }
    out["valid"] = json!(!exhausted && wall >= secs * 0.99 && enough && hit_share >= 0.99);
    // G1 needs verified write-window answers, not just the absence of wrong ones
    out["failed"] = json!(errors > 0 || bad > 0 || ext_failed || checked < MIN_VERIFIED);
    Ok(out)
}

/// D3 window: k writers on their own refs, 8 readers at the latest served `main` head.
fn concurrent_d3<R: RecordStore>(o: &RunOpts, ds: &Arc<Dataset>, p: &mut ProjectedStore<R>, ph: &mut Phase, k: usize, chains: &[Vec<CommitWrite>]) -> Result<Value> {
    let dsa = ds.clone();
    let fixed_snap: Option<Vec<Id>> = None;
    let readers = 8;
    let ready = Arc::new(Barrier::new(readers + k + 1));
    let stop = Arc::new(AtomicBool::new(false));
    let rh: Vec<_> = (0..readers)
        .map(|_| {
            let s = p.connect_typed().unwrap();
            let (d, r, st, fs) = (dsa.clone(), ready.clone(), stop.clone(), fixed_snap.clone());
            std::thread::spawn(move || reader(s, d, r, st, fs.clone()))
        })
        .collect();
    let secs = o.d3_secs;
    let results = Arc::new(Mutex::new(vec![]));
    let wh: Vec<_> = chains
        .iter()
        .map(|chain| {
            let mut s = p.connect_typed().unwrap();
            let chain = chain.clone();
            let (r, res) = (ready.clone(), results.clone());
            std::thread::spawn(move || {
                r.wait();
                let t0 = Instant::now();
                let mut old = None;
                let mut n = 0usize;
                let mut retries = 0u64;
                let mut err = None;
                for c in &chain {
                    if t0.elapsed().as_secs_f64() >= secs {
                        break;
                    }
                    match write_ref(&mut s, c, old, &mut retries) {
                        Ok(true) => {
                            old = Some(c.commit.id);
                            n += 1;
                        }
                        Ok(false) => {
                            err = Some(format!("conflict {}", c.commit.id));
                            break;
                        }
                        Err(e) => {
                            err = Some(format!("{e:#}"));
                            break;
                        }
                    }
                }
                res.lock().unwrap().push((n, chain.len(), retries, err, chain[..n].to_vec()));
            })
        })
        .collect();
    ready.wait();
    let w_start = epoch_ms();
    let t0 = Instant::now();
    for h in wh {
        h.join().unwrap();
    }
    let wall = t0.elapsed().as_secs_f64();
    let w_end = epoch_ms();
    stop.store(true, Ordering::Relaxed);
    let logs: Vec<ReaderLog> = rh.into_iter().map(|h| h.join().unwrap()).collect();
    let res = std::mem::take(&mut *results.lock().unwrap());
    let commits: usize = res.iter().map(|r| r.0).sum();
    let exhausted = res.iter().any(|r| r.0 == r.1);
    for r in &res {
        for c in &r.4 {
            ph.tr.wrote(c);
            ph.o.wrote(c);
        }
    }
    let evs = p.drain_events();
    ph.check(&format!("d3 k={k}: no served-ref events"), evs.is_empty(), json!({"events": evs.len()}));
    let st = summarise(&logs, Some((w_start, w_end)));
    let per: Vec<usize> = serde_json::from_value(st["samples_per_reader"].clone()).unwrap_or_default();
    Ok(json!({
        "k": k, "commits": commits, "wall_s": wall, "commits_per_s": commits as f64 / wall,
        "retries": res.iter().map(|r| r.2).sum::<u64>(), "writer_errors": res.iter().filter_map(|r| r.3.clone()).collect::<Vec<_>>(),
        "chain_exhausted": exhausted, "reader": st, "underpowered": per.iter().any(|n| *n < 200),
    }))
}

// ---------------------------------------------------------------- fixture

/// The store after P1 (W1 + history, refs, projection not persisted), checkpointed and closed;
/// the PostgreSQL fixture is left stopped. Clones of it start the process tests.
pub fn fixture(cand: Cand, size: &str, seed: u64) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let name = fixture_name(cand, size);
    let mut out = json!({"fixture": name});
    with_rec!(cand, &name, true, |rec, open| {
        out["open"] = open;
        let mut p = ProjectedStore::new(rec, "petgraph", &cand.label());
        let mut o = Oracle::new(&ds);
        let mut tr = Tracker::new(&ds.params.repos);
        out["p1"] = load_history(&ds, &mut p, &mut o, &mut tr)?;
        out["checkpoint"] = json!(p.rec().checkpoint()?);
        out["settings"] = json!(p.rec().effective_settings()?);
        p.shutdown()?;
    });
    if cand == Cand::Pg {
        Cluster::new(&name, &pg_bin()?).stop()?;
    }
    Ok(out)
}

/// Self-test probe of the D2 validity assertions (F8): history, then one D2 window. `chain_len`
/// short of the window reproduces the original exhausted chain; `stale` makes the readers use a
/// snapshot fixed before the phase (the original D3 defect).
pub fn d2_probe(cand: Cand, size: &str, seed: u64, out: &Path, chain_len: usize, secs: f64, stale: bool) -> Result<Value> {
    let ds = Arc::new(load_dataset(size, seed, false)?);
    let o = RunOpts { out: out.to_path_buf(), size: size.into(), seed, cand, rep: 0, d2_secs: secs, d2_idle_secs: 1.0, d3: false, d3_secs: 0.0, min_reader_samples: 10, keep: false };
    let name = format!("probe-{}", cand.short());
    let mut v = json!(null);
    with_rec!(cand, &name, true, |rec, _open| {
        let mut p = ProjectedStore::new(rec, "petgraph", &cand.label());
        let mut ph = Phase { ds: &ds, o: Oracle::new(&ds), tr: Tracker::new(&ds.params.repos), checks: vec![], failures: vec![] };
        load_history(&ds, &mut p, &mut ph.o, &mut ph.tr)?;
        // the pools that precede D2 in the dataset (first parents must exist)
        let pre: Vec<&CommitWrite> = ds.w2_1pct.iter().chain(ds.w2_10pct.iter()).chain(ds.w2_branch.iter()).chain(ds.w2_merge.iter().flat_map(|(a, b)| [a, b])).collect();
        for c in pre {
            let old = ph.tr.get(c.commit.repo_id, &c.ref_name);
            let mut r = 0;
            write_ref(&mut p, c, old, &mut r)?;
            ph.tr.wrote(c);
            ph.o.wrote(c);
        }
        p.drain_events();
        let fixed = if stale { Some(ph.tr.main()) } else { None };
        let n = chain_len.min(ds.d2.len());
        let r = concurrent(&o, &ds, &mut p, &mut ph, &ds.d2[..n], 1, secs, None, 2, false, fixed);
        let _ = p.destroy();
        v = r?;
    });
    Ok(v)
}
