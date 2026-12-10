//! E3 self-test: every fix's test, run on the fixed code and, as a negative control, on the
//! original behaviour (`Legacy` switches, the original estimate, the original retry loop, the
//! original `postgresql_embedded` lifecycle, the original flat-manifest reader). A test counts
//! only if it passes on the fixed code and fails on the original. Output:
//! `<out>/selftest/selftest.json`.

use super::*;
use crate::backends::petgraph_proj::PetgraphProj;
use crate::backends::projected::Legacy;
use crate::harness::Op;
use std::sync::Arc;
use std::time::Duration;

struct T {
    rows: Vec<Value>,
}

impl T {
    fn row(&mut self, test: &str, fix: &str, fixed: Result<(bool, Value)>, legacy: Option<Result<(bool, Value)>>) {
        let (fp, fd) = fixed.unwrap_or_else(|e| (false, json!({"error": format!("{e:#}")})));
        let (lp, ld) = match legacy {
            Some(l) => {
                let (p, d) = l.unwrap_or_else(|e| (false, json!({"error": format!("{e:#}")})));
                (Some(p), d)
            }
            None => (None, json!("no original counterpart")),
        };
        let ok = fp && lp != Some(true);
        if !ok {
            eprintln!("    fixed detail: {}", serde_json::to_string(&fd).unwrap_or_default().chars().take(3000).collect::<String>());
            eprintln!("    original detail: {}", serde_json::to_string(&ld).unwrap_or_default().chars().take(1500).collect::<String>());
        }
        eprintln!("[{}] {test} ({fix}): fixed {fp}, original {lp:?}", if ok { "ok" } else { "FAIL" });
        self.rows.push(json!({"test": test, "fix": fix, "passes_on_fixed": fp, "passes_on_original": lp, "valid": ok, "fixed_detail": fd, "original_detail": ld}));
    }
}

type Px = ProjectedStore<crate::backends::sqlite::SqliteStore>;

/// SQLite store at the given size after P1, projection served on `main`.
fn setup(size: &str, seed: u64, name: &str, legacy: Legacy) -> Result<(Arc<Dataset>, Px, Oracle, Tracker)> {
    let ds = Arc::new(load_dataset(size, seed, false)?);
    let rec = open_sqlite(name, true, true)?;
    let mut p = ProjectedStore::new(rec, "petgraph", "selftest");
    p.set_legacy(legacy);
    let mut o = Oracle::new(&ds);
    let mut tr = Tracker::new(&ds.params.repos);
    super::run::load_history(&ds, &mut p, &mut o, &mut tr)?;
    Ok((ds, p, o, tr))
}

/// The main-line pools that precede the merges, written in dataset order (every commit's
/// first parent must exist in the store for checkpoint+delta resolution).
fn write_pools(p: &mut Px, o: &mut Oracle, tr: &mut Tracker, ds: &Dataset, ten: bool) -> Result<()> {
    let n10 = if ten { ds.w2_10pct.len() } else { 0 };
    for c in ds.w2_1pct.iter().chain(ds.w2_10pct.iter().take(n10)).chain(ds.w2_branch.iter()) {
        write(p, o, tr, c)?;
    }
    Ok(())
}

fn write(p: &mut Px, o: &mut Oracle, tr: &mut Tracker, c: &CommitWrite) -> Result<Vec<crate::backends::projected::UpdateEvent>> {
    let old = tr.get(c.commit.repo_id, &c.ref_name);
    let mut r = 0;
    if !write_ref(p, c, old, &mut r)? {
        bail!("conflict");
    }
    tr.wrote(c);
    o.wrote(c);
    Ok(p.drain_events())
}

/// F1, F2, F6: served ref, incremental merge, off-branch merge, update events.
fn refs_scenario(size: &str, seed: u64, legacy: Legacy) -> Result<(bool, Value)> {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-refs", legacy)?;
    let mut checks = serde_json::Map::new();
    write_pools(&mut p, &mut o, &mut tr, &ds, true)?;
    let (fc0, mc0) = &ds.w2_merge[0];
    let before = tr.main();
    let ev = write(&mut p, &mut o, &mut tr, fc0)?;
    checks.insert("feature commit leaves the served head".into(), json!(p.served_heads() == Some(before.clone()) && ev.is_empty()));
    let old = tr.get(mc0.commit.repo_id, "main");
    let ev = write(&mut p, &mut o, &mut tr, mc0)?;
    checks.insert("merge advances the served head".into(), json!(p.served_heads() == Some(tr.main())));
    checks.insert("merge: one event bound to (old, new) with the reference's delta sizes".into(), json!(super::run::check_events(&o, &ev, true, old, mc0.commit.id).0));
    checks.insert("merge: incremental equals a fresh build at the tracker's heads".into(), json!(p.check_against(&tr.main())?["ok"] == json!(true)));
    let main = tr.main();
    let ops: Vec<Op> = ds.params.categories.iter().map(|c| Op::Q1Paths(*c, 6)).chain(std::iter::once(Op::Q5)).collect();
    let v = cell(&mut p, &mut o, &ds, &ops, &main, true, 0, ops.len());
    checks.insert("post-merge graph reads: correct and from the projection".into(), json!(v["failed"] == json!(false)));
    // an off-branch merge: a merge commit on a feature ref whose first parent is the served head
    let (fc1, mc1) = &ds.w2_merge[1];
    write(&mut p, &mut o, &mut tr, fc1)?;
    let mut off = mc1.clone();
    off.ref_name = "wfeat-off".into();
    let before = tr.main();
    let ev = write(&mut p, &mut o, &mut tr, &off)?;
    checks.insert("off-branch merge leaves the served head".into(), json!(p.served_heads() == Some(before) && ev.is_empty()));
    let _ = p.destroy();
    let ok = checks.values().all(|v| v == &json!(true));
    Ok((ok, Value::Object(checks)))
}

/// The G1 oracle itself: a skipped update and a full rebuild substituted for an incremental
/// update must both be detected.
fn oracle_scenario(size: &str, seed: u64) -> Result<(bool, Value)> {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-oracle", Legacy::default())?;
    let c = &ds.w2_1pct[0];
    let old = tr.get(c.commit.repo_id, "main");
    p.rec().w2_commit_ref(c, old)?; // bypasses the projection: a skipped update
    tr.wrote(c);
    o.wrote(c);
    let skipped = p.check_against(&tr.main())?;
    let detected_skip = skipped["ok"] == json!(false) && skipped["heads_match"] == json!(false);
    let c2 = &ds.w2_1pct[1];
    let old2 = tr.get(c2.commit.repo_id, "main");
    p.rec().w2_commit_ref(c2, old2)?;
    tr.wrote(c2);
    p.serve_snapshot(&tr.main())?; // a full rebuild instead of an incremental update
    let ev = p.drain_events();
    let detected_rebuild = !super::run::check_events(&o, &ev, true, old2, c2.commit.id).0;
    let _ = p.destroy();
    Ok((detected_skip && detected_rebuild, json!({"skipped_update_detected": detected_skip, "rebuild_substitution_detected": detected_rebuild, "skip_check": skipped})))
}

/// F3: a served-ref move forced between the freshness check and the read, for every graph read.
fn race_scenario(size: &str, seed: u64, legacy: Legacy) -> Result<(bool, Value)> {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-race", legacy)?;
    for c in &ds.w2_1pct {
        write(&mut p, &mut o, &mut tr, c)?;
    }
    let a = tr.main();
    let c = &ds.w2_10pct[0];
    p.rec().w2_commit_ref(c, tr.get(c.commit.repo_id, "main"))?;
    o.wrote(c);
    let mut b = a.clone();
    b[0] = c.commit.id;
    let other = ds.params.q2_pairs[0].1.clone();
    let mut ops: Vec<Op> = vec![];
    ops.extend(ds.params.categories.iter().map(|x| Op::Q1Paths(*x, 6)));
    ops.extend(ds.params.categories.iter().map(|x| Op::Q1Reach(*x, 12)));
    ops.extend(ds.params.paths.iter().map(|x| Op::Q4(x.clone())));
    ops.push(Op::Q5);
    ops.extend(ds.params.entities.iter().map(|e| Op::Q6N(*e)));
    // per operation kind, the first input whose answer differs between A and B
    let mut chosen: BTreeMap<String, Op> = BTreeMap::new();
    for op in ops {
        let k = format!("{op:?}").split('(').next().unwrap().to_string();
        if chosen.contains_key(&k) {
            continue;
        }
        if o.digest(&op, &a, &ds)? != o.digest(&op, &b, &ds)? {
            chosen.insert(k, op);
        }
    }
    let mut res = serde_json::Map::new();
    let swapper = p.connect_typed()?;
    let swapper = Arc::new(std::sync::Mutex::new(swapper));
    let mut run_one = |p: &mut Px, label: &str, f: &mut dyn FnMut(&mut Px) -> Result<Digest>, want: Digest| -> Result<bool> {
        p.serve_refs(&a, &vec!["main".to_string(); a.len()])?;
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let (dtx, drx) = std::sync::mpsc::channel::<()>();
        let sw = swapper.clone();
        let bb = b.clone();
        let h = std::thread::spawn(move || {
            if rx.recv().is_ok() {
                let mut s = sw.lock().unwrap();
                let _ = s.serve_refs(&bb, &vec!["main".to_string(); bb.len()]);
                let _ = dtx.send(());
            }
        });
        let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let fired2 = fired.clone();
        let drx = Arc::new(std::sync::Mutex::new(drx));
        p.set_race_hook(Some(Arc::new(move || {
            if !fired2.swap(true, std::sync::atomic::Ordering::SeqCst) {
                let _ = tx.send(());
                let _ = drx.lock().unwrap().recv_timeout(Duration::from_millis(1500));
            }
        })));
        let got = f(p);
        p.set_race_hook(None);
        h.join().unwrap();
        let ok = got.map(|d| d == want).unwrap_or(false);
        res.insert(label.to_string(), json!(ok));
        Ok(ok)
    };
    let mut all = true;
    for (k, op) in &chosen {
        let want = o.digest(op, &a, &ds)?;
        let ds2 = ds.clone();
        let op2 = op.clone();
        let aa = a.clone();
        all &= run_one(&mut p, k, &mut |p: &mut Px| Ok(call_raw(p, &op2, &aa, &ds2)?.digest().unwrap()), want)?;
    }
    // Q2 edge diff: one side at the served head
    let want_q2 = o.r.q2_edge_diff(&a, &other)?.digest();
    let want_q2_b = o.r.q2_edge_diff(&b, &other)?.digest();
    if want_q2 != want_q2_b {
        let (aa, oo) = (a.clone(), other.clone());
        all &= run_one(&mut p, "Q2Edge", &mut |p: &mut Px| Ok(p.q2_edge_diff(&aa, &oo)?.digest()), want_q2)?;
    }
    let _ = p.destroy();
    let _ = &mut tr;
    Ok((all && chosen.len() >= 4, json!({"ops": res, "kinds_with_differing_answers": chosen.len()})))
}

/// F4: a delta adds a category-to-host path through nodes the build never saw.
fn flags_scenario(legacy: bool) -> Result<(bool, Value)> {
    let mut g = PetgraphProj::new();
    g.build(&[NodeRow { id: 1, kind: KIND_CATEGORY.into() }], &[])?;
    let edges = vec![EdgeRow { claim_id: 10, key: 10, src: 1, dst: 2, status: Status::Observed }, EdgeRow { claim_id: 11, key: 11, src: 2, dst: 3, status: Status::Observed }];
    let nodes = vec![NodeRow { id: 2, kind: "function".into() }, NodeRow { id: 3, kind: KIND_HOST.into() }, NodeRow { id: 4, kind: KIND_CATEGORY.into() }];
    let edges2 = [edges.clone(), vec![EdgeRow { claim_id: 12, key: 12, src: 4, dst: 3, status: Status::Observed }]].concat();
    if legacy {
        g.apply_delta(&[], &edges2)?;
    } else {
        g.apply_delta_nodes(&[], &edges2, &nodes)?;
    }
    let mut fresh = PetgraphProj::new();
    fresh.build(&[vec![NodeRow { id: 1, kind: KIND_CATEGORY.into() }], nodes].concat(), &edges2)?;
    let leaks: Vec<(Id, Id)> = g.leaks()?.into_iter().map(|l| (l.category, l.host)).collect();
    let want: Vec<(Id, Id)> = fresh.leaks()?.into_iter().map(|l| (l.category, l.host)).collect();
    let ok = !want.is_empty() && leaks == want && g.node_flags() == fresh.node_flags();
    Ok((ok, json!({"leaks": leaks, "want": want})))
}

/// F5: the second-process reader answers Q3 correctly on a delta store.
fn reader_scenario(size: &str, seed: u64, out: &Path, flat: bool) -> Result<(bool, Value)> {
    let (ds, mut p, mut o, tr) = setup(size, seed, "st-reader", Legacy::default())?;
    drop(p.rec().checkpoint());
    let params = out.join("tmp").join("st-reader.json");
    write_json(&params, &json!({"snap": tr.main(), "repo": ds.params.repos[0], "requirements": ds.params.requirements, "categories": ds.params.categories, "entities": ds.params.entities}))?;
    let mut args = vec!["reader", "--cand", "sqlite", "--sync", "full", "--store", "st-reader", "--params"];
    let ps = params.display().to_string();
    args.push(&ps);
    args.extend(["--secs", "5", "--once", "1", "--nowait", "1"]);
    if flat {
        args.extend(["--manifest", "flat"]);
    }
    let k = super::procs::spawn_child(&args)?;
    let (lines, _) = super::procs::finish(k, 60.0)?;
    let v: Value = lines.iter().rev().find_map(|(_, l)| l.strip_prefix("RESULT").and_then(|r| serde_json::from_str(r.trim()).ok())).context("no RESULT")?;
    let s = &v["samples"][0];
    let snap: Vec<Id> = serde_json::from_value(s["snap"].clone())?;
    let want = o.digest(&Op::Q3(ds.params.requirements[0]), &snap, &ds)?;
    let got = Digest { hash: s["digest"]["hash"].as_str().unwrap_or("").into(), rows: s["digest"]["rows"].as_u64().unwrap_or(0) };
    let _ = p.destroy();
    Ok((got == want && want.rows > 0 && v["settings"]["graph_variant"] == json!("step"), json!({"got": got, "want": want, "settings": v["settings"]})))
}

/// F12: the counting allocator is calibrated, and the corrected estimate is within 2% of the
/// live bytes of a projection built (and updated) in this isolated process.
pub fn memtest(size: &str, seed: u64) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let r = Reference::new(&ds);
    let snap = ds.snap_hist.clone();
    let edges = r.snap_edges(&snap);
    let repos: HashSet<Id> = ds.params.repos.iter().cloned().collect();
    let nodes: Vec<NodeRow> = ds.initial.base.entities.iter().filter(|e| repos.contains(&e.repo_id)).map(|e| NodeRow { id: e.id, kind: e.kind.clone() }).collect();
    let a0 = alloc::live();
    let probe = vec![7u8; 10 << 20];
    let a1 = alloc::live();
    drop(probe);
    let calib = (a1 - a0) as f64 / (10 << 20) as f64;
    let b0 = alloc::live();
    let mut g = PetgraphProj::new();
    g.build(&nodes, &edges)?;
    let built = (alloc::live() - b0) as f64;
    let est = g.est_bytes() as f64;
    let legacy = g.legacy_est_bytes() as f64;
    // retained bytes after incremental updates
    let mut cur = snap.clone();
    for c in ds.w2_1pct.iter().take(10) {
        let before: HashSet<Id> = r.manifest_of(cur[0]).iter().cloned().collect();
        let after: HashSet<Id> = r.manifest_of(c.commit.id).iter().cloned().collect();
        let mut s2 = cur.clone();
        s2[0] = c.commit.id;
        let e_new: Vec<EdgeRow> = r.snap_edges(&s2);
        let old_ids: HashSet<Id> = r.snap_edges(&cur).into_iter().map(|e| e.claim_id).collect();
        let new_ids: HashSet<Id> = e_new.iter().map(|e| e.claim_id).collect();
        let removed: Vec<Id> = old_ids.difference(&new_ids).cloned().collect();
        let added: Vec<EdgeRow> = e_new.into_iter().filter(|e| !old_ids.contains(&e.claim_id)).collect();
        let _ = (before, after);
        g.apply_delta_nodes(&removed, &added, &[])?;
        cur = s2;
    }
    let updated = (alloc::live() - b0) as f64;
    let est_u = g.est_bytes() as f64;
    Ok(json!({"calibration_ratio": calib, "built_live_bytes": built, "est_bytes": est, "legacy_est_bytes": legacy, "est_error": (est - built) / built, "legacy_error": (legacy - built) / built,
        "after_updates_live_bytes": updated, "est_after_updates": est_u, "est_error_after_updates": (est_u - updated) / updated}))
}

fn memtest_check(v: &Value, legacy: bool) -> (bool, Value) {
    let calib = v["calibration_ratio"].as_f64().unwrap_or(0.0);
    let e = if legacy { v["legacy_error"].as_f64().unwrap_or(1.0) } else { v["est_error"].as_f64().unwrap_or(1.0) };
    let eu = v["est_error_after_updates"].as_f64().unwrap_or(1.0);
    let ok = (calib - 1.0).abs() < 0.01 && e.abs() <= 0.02 && (legacy || eu.abs() <= 0.02);
    (ok, v.clone())
}

/// F10: settings read back on every connection type; checkpoint shrinks the WAL.
fn sqlite_settings(size: &str, seed: u64, legacy: bool) -> Result<(bool, Value)> {
    let ds = load_dataset(size, seed, false)?;
    let path = sqlite_path("st-settings")?;
    for suf in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suf}", path.display()));
    }
    let mut s = if legacy { crate::backends::sqlite::SqliteStore::open(path, Manifest::Delta, "st") } else { open_sqlite("st-settings", true, true) }?;
    s.w1_bulk_load(&ds.initial)?;
    for c in ds.history.iter().take(20) {
        s.w2_commit(c)?;
    }
    let mut other = s.connect_record()?;
    let a = s.effective_settings()?;
    let b = other.effective_settings()?;
    let want = |m: &BTreeMap<String, String>| m.get("synchronous").map(|x| x.as_str()) == Some("2") && m.get("temp_store").map(|x| x.as_str()) == Some("2") && m.get("journal_size_limit").map(|x| x.as_str()) == Some("67108864");
    let ck = s.checkpoint()?;
    let ok = want(&a) && want(&b) && ck.wal_bytes_before > 0 && ck.wal_bytes_after == 0;
    drop(other);
    let _ = s.destroy();
    Ok((ok, json!({"main": a, "second_connection": b, "checkpoint": ck})))
}

/// Retry: a failure after the commit is never retried.
fn retry_scenario(size: &str, seed: u64, legacy: bool) -> Result<(bool, Value)> {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-retry", Legacy::default())?;
    let c = &ds.w2_1pct[0];
    p.fail_next_update();
    let r = if legacy {
        // the original loop: the projection update fails after the commit and it retries
        let mut errs = BTreeMap::new();
        let r = legacy_write_retry(&mut p, c, &mut errs);
        json!({"result": r.is_ok(), "errors": errs})
    } else {
        let mut retries = 0;
        let r = write_ref(&mut p, c, tr.get(c.commit.repo_id, "main"), &mut retries);
        json!({"result": r.as_ref().map(|b| *b).map_err(|e| format!("{e:#}")), "retries": retries})
    };
    let pr = p.rec().presence(c)?;
    tr.wrote(c);
    o.wrote(c);
    let _ = p.destroy();
    let errs = r["errors"].to_string();
    let no_duplicate_attempt = !errs.contains("UNIQUE") && !errs.contains("duplicate") && r["retries"] != json!(1);
    let reported = r["result"].to_string().contains("after commit");
    Ok((pr.whole(c) && no_duplicate_attempt && reported, json!({"run": r, "presence": pr})))
}

// ---------------------------------------------------------------- PostgreSQL lifecycle (F9)

fn tree_fingerprint(p: &Path) -> Vec<(String, u64, i64)> {
    let mut v = vec![];
    fn walk(p: &Path, v: &mut Vec<(String, u64, i64)>) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    walk(&e.path(), v);
                } else {
                    use std::os::unix::fs::MetadataExt;
                    v.push((e.path().display().to_string(), m.len(), m.mtime()));
                }
            }
        }
    }
    walk(p, &mut v);
    v.sort();
    v
}

fn lifecycle_tests(t: &mut T, out: &Path) -> Result<()> {
    let bin = pg_bin()?;
    // (i) concurrent start: one server, both connect
    let concurrent = |nolock: bool| -> Result<(bool, Value)> {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        c.stop()?;
        let env: Vec<(&str, String)> = if nolock { vec![("E3_NO_START_LOCK", "1".into())] } else { vec![] };
        let ks: Vec<_> = (0..2).map(|_| super::procs::spawn_child_env(&["pg-start", "--cand", "pg", "--store", "st-life"], &env)).collect::<Result<_>>()?;
        let mut rs = vec![];
        for k in ks {
            let (lines, _) = super::procs::finish(k, 120.0)?;
            rs.push(lines.iter().rev().find_map(|(_, l)| l.strip_prefix("RESULT").and_then(|r| serde_json::from_str::<Value>(r.trim()).ok())).unwrap_or(json!({})));
        }
        let started = rs.iter().filter(|r| r["start"]["action"] == json!("started")).count();
        let reused = rs.iter().filter(|r| r["start"]["action"] == json!("reused")).count();
        c.destroy()?;
        Ok((started == 1 && reused == 1, json!(rs)))
    };
    t.row("F9 (i) concurrent start: one server, both reuse it", "F9", concurrent(false), Some(concurrent(true)));
    // (ii) one process exits while another is mid-query
    let exit_mid_query = || -> Result<(bool, Value)> {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        c.stop()?;
        let mut b = super::procs::spawn_child(&["pg-start", "--cand", "pg", "--store", "st-life", "--hold", "3"])?;
        super::procs::wait_line(&mut b, "HOLDING", 120.0)?;
        let a = super::procs::spawn_child(&["pg-start", "--cand", "pg", "--store", "st-life"])?;
        let (la, _) = super::procs::finish(a, 60.0)?;
        let (lb, _) = super::procs::finish(b, 60.0)?;
        let rb = lb.iter().rev().find_map(|(_, l)| l.strip_prefix("RESULT").and_then(|r| serde_json::from_str::<Value>(r.trim()).ok())).unwrap_or(json!({}));
        c.destroy()?;
        Ok((rb["hold_ok"] == json!(true), json!({"a": la, "b": rb})))
    };
    let embedded_drop = || -> Result<(bool, Value)> {
        // the original lifecycle: postgresql_embedded's Drop stops the server another user holds
        let srv = crate::backends::pg::PgServer::start_new(&root(), "st-legacy-drop")?;
        let mut cl = srv.connect()?;
        let h = std::thread::spawn(move || cl.query_one("SELECT pg_sleep(3)::text", &[]).map(|_| ()).map_err(|e| e.to_string()));
        std::thread::sleep(Duration::from_millis(500));
        drop(srv);
        let r = h.join().unwrap();
        let _ = std::fs::remove_dir_all(root().join("data").join("pg-st-legacy-drop"));
        Ok((r.is_ok(), json!({"held_query": r})))
    };
    t.row("F9 (ii) a process exiting does not stop a server another process uses", "F9", exit_mid_query(), Some(embedded_drop()));
    // (iii) stale postmaster.pid: dead PID after kill -9, and a PID reused by another process
    let stale = |raw_pg_ctl: bool| -> Result<(bool, Value)> {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        let pm = c.postmaster_pid().context("no pid")?;
        super::procs::kill9(pm);
        std::thread::sleep(Duration::from_millis(500));
        let dead = if raw_pg_ctl { json!(null) } else { json!(c.ensure_running().map(|r| r.action).map_err(|e| e.to_string())) };
        c.stop()?;
        // a live process that is not a postmaster holds the recorded PID
        let mut sleeper = std::process::Command::new("sleep").arg("30").spawn()?;
        let lockf = c.data.join("postmaster.pid");
        std::fs::write(&lockf, format!("{}\n{}\n", sleeper.id(), c.data.display()))?;
        let reused = if raw_pg_ctl {
            let o = std::process::Command::new(bin.join("pg_ctl")).arg("-D").arg(&c.data).args(["-w", "-t", "20", "-o"]).arg(format!("-k {} -c listen_addresses=''", c.sock.display())).arg("start").output()?;
            json!(if o.status.success() { Ok("started".to_string()) } else { Err(String::from_utf8_lossy(&o.stderr).to_string()) })
        } else {
            json!(c.ensure_running().map(|r| r.action).map_err(|e| e.to_string()))
        };
        let _ = sleeper.kill();
        c.destroy()?;
        let ok = (raw_pg_ctl || dead["Ok"] == json!("started_after_stale_pid")) && (reused["Ok"] == json!("started_after_stale_pid") || reused["Ok"] == json!("started"));
        Ok((ok, json!({"dead_pid": dead, "reused_pid": reused})))
    };
    t.row("F9 (iii) stale postmaster.pid (dead PID; PID reused by another process)", "F9", stale(false), Some(stale(true)));
    // (iv) a planted data directory is refused, unmodified
    let planted = |legacy: bool| -> Result<(bool, Value)> {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        c.stop()?;
        let tmp = lifecycle::app_dir().join("st-planted-src");
        let _ = std::fs::remove_dir_all(&tmp);
        let o = std::process::Command::new(bin.join("initdb")).arg("-D").arg(&tmp).args(["-A", "trust", "--no-instructions"]).output()?;
        if !o.status.success() {
            bail!("initdb for the planted directory failed");
        }
        std::fs::remove_dir_all(&c.data)?;
        std::fs::rename(&tmp, &c.data)?;
        let before = tree_fingerprint(&c.data);
        let r = if legacy {
            // the original lifecycle: postgresql_embedded skips initdb when postgresql.conf exists
            let mut st = postgresql_embedded::Settings::new();
            st.version = postgresql_embedded::VersionReq::parse("=17")?;
            st.installation_dir = root().join(".tools").join("postgresql");
            st.data_dir = c.data.clone();
            st.port = std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
            st.password_file = lifecycle::app_dir().join("st-planted.pgpass");
            st.temporary = false;
            let mut pg = postgresql_embedded::blocking::PostgreSQL::new(st);
            let r = pg.setup().and_then(|_| pg.start());
            let accepted = r.is_ok();
            let _ = pg.stop();
            json!({"accepted_planted_directory": accepted, "error": r.err().map(|e| e.to_string())})
        } else {
            json!({"result": c.ensure_running().map(|r| r.action).map_err(|e| e.to_string())})
        };
        let after = tree_fingerprint(&c.data);
        let refused = r["result"]["Err"].as_str().is_some_and(|e| e.contains("refusing"));
        c.destroy()?;
        let _ = std::fs::remove_file(lifecycle::app_dir().join("st-planted.pgpass"));
        Ok((refused && before == after, json!({"run": r, "unmodified": before == after})))
    };
    t.row("F9 (iv) a planted data directory is refused and left unmodified", "F9", planted(false), Some(planted(true)));
    // (v) socket only: no TCP listener (a finding for the security design)
    let socket_only = || -> Result<(bool, Value)> {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        let mut s = PgStore::open_managed(c.clone(), Manifest::Delta, "st").map(|x| x.0)?;
        let set = s.effective_settings()?;
        let tcp = std::net::TcpStream::connect_timeout(&"127.0.0.1:5432".parse()?, Duration::from_millis(500)).is_ok();
        drop(s);
        c.destroy()?;
        Ok((set["listen_addresses"].is_empty() && !tcp, json!({"settings": set, "tcp_5432_open": tcp})))
    };
    t.row("F9 (v) Unix socket only: listen_addresses is empty, no TCP listener", "F9", socket_only(), None);
    // cold start includes the server start (F11)
    let cold_delay = |legacy: bool| -> Result<(bool, Value)> {
        let fx = "st-cold";
        let c = Cluster::new(fx, &bin);
        c.destroy()?;
        let ds = load_dataset("S", 42, false)?;
        let (mut s, _) = PgStore::open_managed({
            c.init()?;
            c.clone()
        }, Manifest::Delta, fx)?;
        s.w1_bulk_load(&ds.initial)?;
        for cw in &ds.history {
            s.w2_commit(cw)?;
        }
        s.ref_set(ds.params.repos[0], "main", ds.snap_hist[0])?;
        drop(s);
        let bp = out.join("tmp").join("st-cold.json");
        write_json(&bp, &json!({"snap": ds.snap_hist, "repo": ds.params.repos[0], "requirement": ds.params.requirements[0], "entity": ds.params.entities[0], "category": ds.params.categories[0]}))?;
        let field = if legacy { "open_to_answer_s" } else { "spawn_to_answer_s" };
        c.stop()?;
        let a = super::procs::cold_once(Cand::Pg, fx, "q3", &bp, &[])?;
        c.stop()?;
        let b = super::procs::cold_once(Cand::Pg, fx, "q3", &bp, &[("E3_INJECT_START_DELAY_MS", "700".into())])?;
        c.destroy()?;
        let d = b[field].as_f64().unwrap_or(0.0) - a[field].as_f64().unwrap_or(0.0);
        Ok((d >= 0.6, json!({"field": field, "difference_s": d, "without": a, "with_700ms_delay": b})))
    };
    t.row("F11 cold start includes the server start (injected 700 ms delay is measured)", "F11", cold_delay(false), Some(cold_delay(true)));
    Ok(())
}

/// F13: an E3 run writes only under its output directory; the original results tree, made
/// read-only for the test, is unchanged (ignored `results/raw` included).
fn output_isolation(out: &Path, legacy: bool) -> Result<(bool, Value)> {
    let results = root().join("results");
    let before = tree_fingerprint(&results);
    let chmod = |m: &str| std::process::Command::new("chmod").args(["-R", m]).arg(&results).status();
    chmod("a-w")?;
    let exe = std::env::current_exe()?;
    let tmp = out.join("tmp").join("isolation");
    let r = if legacy {
        std::process::Command::new(&exe).args(["run", "--size", "S", "--candidates", "sqlite", "--skip-d2", "--skip-d3", "--label", "e3-negative-control"]).output()
    } else {
        std::process::Command::new(&exe).args(["e3", "run", "--size", "S", "--cand", "sqlite", "--d2-secs", "3", "--d2-idle-secs", "1", "--min-reader-samples", "10", "--out"]).arg(&tmp).output()
    };
    chmod("u+w")?;
    let r = r?;
    let after = tree_fingerprint(&results);
    let wrote = legacy || tmp.join("raw").join("S-sqlite-full-rep0.json").exists();
    let ok = r.status.success() && before == after && wrote;
    Ok((ok, json!({"exit": r.status.code(), "results_tree_unchanged": before == after, "output_written": wrote, "stderr_tail": String::from_utf8_lossy(&r.stderr).chars().rev().take(300).collect::<String>().chars().rev().collect::<String>()})))
}

pub fn selftest(out: &Path, size: &str, seed: u64, pg: bool) -> Result<Value> {
    let mut t = T { rows: vec![] };
    out_dir(out, "tmp")?;
    let l1 = Legacy { advance_any_child: true, ..Default::default() };
    t.row("F1/F2/F6 served ref, incremental merge, off-branch merge, bound events", "F1 F2 F6", refs_scenario(size, seed, Legacy::default()), Some(refs_scenario(size, seed, l1)));
    t.row("G1 oracle detects a skipped update and a rebuild substituted for an incremental update", "F7 oracle", oracle_scenario(size, seed), None);
    let l3 = Legacy { split_lock: true, ..Default::default() };
    t.row("F3 ref move forced between check and read (Q1 paths, Q1 reach, Q2, Q4, Q5, Q6)", "F3", race_scenario(size, seed, Legacy::default()), Some(race_scenario(size, seed, l3)));
    t.row("F4 delta-added category and host nodes keep their flags", "F4", flags_scenario(false), Some(flags_scenario(true)));
    t.row("F5 second-process reader answers Q3 on the delta store", "F5", reader_scenario(size, seed, out, false), Some(reader_scenario(size, seed, out, true)));
    let probe = |len: usize, stale: bool| -> Result<(bool, Value)> {
        let v = super::run::d2_probe(Cand::Sqlite { sync_full: true }, size, seed, out, len, 4.0, stale)?;
        Ok((v["valid"] == json!(true) && v["failed"] == json!(false), v))
    };
    t.row("F8 D2 chain outlasts the window", "F8", probe(D2_COMMITS, false), Some(probe(40, false)));
    t.row("F8 readers at the latest head hit the projection (D3 stale snapshot)", "F8", probe(D2_COMMITS, false), Some(probe(D2_COMMITS, true)));
    t.row("F10 SQLite settings on every connection; checkpoint truncates the WAL", "F10", sqlite_settings(size, seed, false), Some(sqlite_settings(size, seed, true)));
    // F12 runs in an isolated child process
    let mem = || -> Result<Value> {
        let k = super::procs::spawn_child(&["memtest", "--cand", "sqlite", "--size", "M"])?;
        let (lines, _) = super::procs::finish(k, 600.0)?;
        lines.iter().rev().find_map(|(_, l)| l.strip_prefix("RESULT").and_then(|r| serde_json::from_str(r.trim()).ok())).context("no memtest result")
    };
    let m = mem();
    let (mf, ml) = match &m {
        Ok(v) => (Ok(memtest_check(v, false)), Ok(memtest_check(v, true))),
        Err(e) => (Err(anyhow::anyhow!("{e:#}")), Err(anyhow::anyhow!("{e:#}"))),
    };
    t.row("F12 projection memory: calibrated counter, estimate within 2% (size M)", "F12", mf, Some(ml));
    t.row("F13 output only under --out; the original results tree unchanged (read-only)", "F13", output_isolation(out, false), Some(output_isolation(out, true)));
    t.row("retry: a failure after the commit is reported, never retried", "retry", retry_scenario(size, seed, false), Some(retry_scenario(size, seed, true)));
    // crash oracle at S (needs the S fixtures)
    let crash = |ack_before: bool| -> Result<(bool, Value)> {
        let v = super::procs::crash_one(Cand::Sqlite { sync_full: true }, size, seed, out, "in_tx", ack_before)?;
        Ok((v["ok"] == json!(true), v))
    };
    super::run::fixture(Cand::Sqlite { sync_full: true }, size, seed)?;
    t.row("crash oracle: an acknowledged write lost is detected (ack-before-commit control)", "P8 oracle", crash(false), Some(crash(true)));
    if pg {
        lifecycle_tests(&mut t, out)?;
        super::run::fixture(Cand::Pg, size, seed)?;
        let cl = |c: Cand| -> Result<(bool, Value)> {
            let v = super::procs::cli(c, size, seed, &out.join("selftest-cli"), 1, &[2])?;
            Ok((v["g2_pass"] == json!(true), json!({"failures": v["failures"], "conflict_ok": v["conflict"]["ok"], "observer_ok": v["observer"]["ok"]})))
        };
        t.row("P7 smoke (SQLite): CLI round, same-ref conflict, already-open observer", "P7", cl(Cand::Sqlite { sync_full: true }), None);
        t.row("P7 smoke (PostgreSQL): CLI round, same-ref conflict, already-open observer", "P7", cl(Cand::Pg), None);
    }
    let all_valid = t.rows.iter().all(|r| r["valid"] == json!(true));
    let res = json!({"size": size, "seed": seed, "all_valid": all_valid, "tests": t.rows, "env": env_meta()});
    write_json(&out.join("selftest").join("selftest.json"), &res)?;
    Ok(res)
}
