//! E3 self-test: every fix's test, run on the fixed code and, as a negative control, on the
//! original behaviour (`Legacy` switches, the original estimate, the original retry loop, the
//! original `postgresql_embedded` lifecycle, the original flat-manifest reader, the original
//! harness). A row is valid only if the test passes on the fixed code and, where an original
//! counterpart exists, fails on it *for the named reason* (an error in the control is not a
//! failure for the reason). Output: `<out>/selftest/selftest.json`.

use super::*;
use crate::backends::projected::{Inject, Legacy, UpdateEvent};
use crate::harness::Op;
use std::sync::Arc;
use std::time::Duration;

type R = Result<(bool, Value)>;

struct T {
    rows: Vec<Value>,
}

impl T {
    fn row(&mut self, test: &str, fix: &str, fixed: R, legacy: Option<R>, reason: &str, why: &dyn Fn(&Value) -> bool) {
        let (fp, fd) = fixed.unwrap_or_else(|e| (false, json!({"error": format!("{e:#}")})));
        let (lp, ld, lr) = match legacy {
            Some(Ok((p, d))) => {
                let r = why(&d);
                (Some(p), d, Some(r))
            }
            Some(Err(e)) => (Some(true), json!({"error": format!("{e:#}"), "note": "an error in the control does not count as a failure"}), Some(false)),
            None => (None, json!("no original counterpart"), None),
        };
        let ok = fp && (lp.is_none() || (lp == Some(false) && lr == Some(true)));
        eprintln!("[{}] {test} ({fix}): fixed {fp}, original {lp:?}, reason shown {lr:?}", if ok { "ok" } else { "FAIL" });
        if !ok {
            eprintln!("    fixed detail: {}", serde_json::to_string(&fd).unwrap_or_default().chars().take(2000).collect::<String>());
            eprintln!("    original detail: {}", serde_json::to_string(&ld).unwrap_or_default().chars().take(1500).collect::<String>());
        }
        self.rows.push(json!({"test": test, "fix": fix, "passes_on_fixed": fp, "passes_on_original": lp, "original_fails_for_reason": lr, "reason": reason, "valid": ok, "fixed_detail": fd, "original_detail": ld}));
    }
}

fn no_reason(_: &Value) -> bool {
    true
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

/// The main-line pools that precede the merges, in dataset order (first parents must exist).
fn write_pools(p: &mut Px, o: &mut Oracle, tr: &mut Tracker, ds: &Dataset) -> Result<()> {
    for c in ds.w2_1pct.iter().chain(ds.w2_10pct.iter()).chain(ds.w2_branch.iter()) {
        write(p, o, tr, c)?;
    }
    Ok(())
}

fn write(p: &mut Px, o: &mut Oracle, tr: &mut Tracker, c: &CommitWrite) -> Result<Vec<UpdateEvent>> {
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
fn refs_scenario(size: &str, seed: u64, legacy: Legacy) -> R {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-refs", legacy)?;
    let mut checks = serde_json::Map::new();
    write_pools(&mut p, &mut o, &mut tr, &ds)?;
    let (fc0, mc0) = &ds.w2_merge[0];
    let before = tr.main();
    let ev = write(&mut p, &mut o, &mut tr, fc0)?;
    checks.insert("feature commit leaves the served head".into(), json!(p.served_heads() == Some(before.clone()) && ev.is_empty()));
    let old = tr.get(mc0.commit.repo_id, "main");
    let g0 = p.generation();
    let ev = write(&mut p, &mut o, &mut tr, mc0)?;
    checks.insert("merge advances the served head".into(), json!(p.served_heads() == Some(tr.main())));
    checks.insert("merge: one incremental event bound to (old, new) with the reference's delta sizes".into(), json!(super::run::check_events(&o, &ev, true, old, mc0.commit.id, g0, p.generation()).0));
    checks.insert("merge: incremental equals a fresh build at the tracker's heads".into(), json!(p.check_against(&tr.main())?["ok"] == json!(true)));
    let main = tr.main();
    let ops: Vec<Op> = ds.params.categories.iter().map(|c| Op::Q1Paths(*c, 6)).chain(std::iter::once(Op::Q5)).collect();
    let v = cell(&mut p, &mut o, &ds, &ops, &main, true, 0, ops.len());
    checks.insert("post-merge graph reads: correct and from the projection".into(), json!(v["failed"] == json!(false)));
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

/// The G1 oracle: a skipped update, and a full rebuild that reports a plausible delta event,
/// are both detected.
fn oracle_scenario(size: &str, seed: u64) -> R {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-oracle", Legacy::default())?;
    let c = &ds.w2_1pct[0];
    let old = tr.get(c.commit.repo_id, "main");
    p.rec().w2_commit_ref(c, old)?; // bypasses the projection: a skipped update
    tr.wrote(c);
    o.wrote(c);
    let skipped = p.check_against(&tr.main())?;
    let detected_skip = skipped["ok"] == json!(false) && skipped["heads_match"] == json!(false);
    p.serve_snapshot(&tr.main())?;
    let c2 = &ds.w2_1pct[1];
    let old2 = tr.get(c2.commit.repo_id, "main");
    let g0 = p.generation();
    p.rec().w2_commit_ref(c2, old2)?;
    tr.wrote(c2);
    p.serve_snapshot(&tr.main())?; // a full rebuild instead of an incremental update...
    let (rm, add) = o.delta_counts(old2.unwrap(), c2.commit.id);
    // ...that reports a plausible event, with the right heads, sizes and the old generation
    p.push_event(UpdateEvent { seq: 0, repo_id: c2.commit.repo_id, ref_name: "main".into(), old_head: old2.unwrap(), new_head: c2.commit.id, removed: rm as u64, added: add as u64, generation: g0, fetch_s: 0.0, apply_s: 0.0, staleness_s: 0.0 });
    let ev = p.drain_events();
    let (passed, d) = super::run::check_events(&o, &ev, true, old2, c2.commit.id, g0, p.generation());
    let _ = p.destroy();
    Ok((detected_skip && !passed, json!({"skipped_update_detected": detected_skip, "plausible_rebuild_detected": !passed, "rebuild_check": d})))
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v
}

/// F3: a served-ref move forced between the freshness check and the read, for all six graph
/// operation kinds, each with an input whose projection step differs between the two snapshots.
fn race_scenario(size: &str, seed: u64, legacy: Legacy) -> R {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-race", legacy)?;
    let a = tr.main();
    // B: far from A; every main pool commit written through the record store only
    let mut last = 0;
    for c in ds.w2_1pct.iter().chain(ds.w2_10pct.iter()) {
        p.rec().w2_commit_ref(c, tr.get(c.commit.repo_id, "main"))?;
        tr.wrote(c);
        o.wrote(c);
        last = c.commit.id;
    }
    let mut b = a.clone();
    b[0] = last;
    let pa = p.fresh_projection(&a)?;
    let pb = p.fresh_projection(&b)?;
    let repo0 = ds.params.repos[0];
    let ents = &ds.initial.base.entities;
    let cats: Vec<Id> = ents.iter().filter(|e| e.kind == KIND_CATEGORY && e.repo_id == repo0).map(|e| e.id).collect();
    let fns: Vec<Id> = ents.iter().filter(|e| e.repo_id == repo0 && (e.kind == "function" || e.kind == "field")).map(|e| e.id).take(3000).collect();
    let paths: Vec<String> = ds.initial.base.units.iter().filter(|u| u.repo_id == repo0 && u.kind == UnitKind::File).map(|u| u.path.clone()).take(800).collect();
    let mut chosen: BTreeMap<&str, Op> = BTreeMap::new();
    let ps = |p: &dyn Projection, c: Id| p.paths(c, 6, None).map(|v| sorted(v.into_iter().map(sorted).collect::<Vec<_>>())).ok();
    if let Some(c) = cats.iter().find(|c| ps(pa.as_ref(), **c) != ps(pb.as_ref(), **c)) {
        chosen.insert("Q1Paths", Op::Q1Paths(*c, 6));
    }
    if let Some(c) = cats.iter().find(|c| pa.reach(**c, 12).map(sorted).ok() != pb.reach(**c, 12).map(sorted).ok()) {
        chosen.insert("Q1Reach", Op::Q1Reach(*c, 12));
    }
    let lk = |p: &dyn Projection| p.leaks().map(|v| v.into_iter().map(|l| (l.category, l.host, l.dist)).collect::<Vec<_>>()).ok();
    if lk(pa.as_ref()) != lk(pb.as_ref()) {
        chosen.insert("Q5", Op::Q5);
    }
    // Q6: the claims at A of the nodes within two hops at B must differ from the answer at A
    for e in &fns {
        let (na, nb) = (pa.within(*e, 2)?, pb.within(*e, 2)?);
        if sorted(na.clone()) != sorted(nb.clone()) && p.rec().q6_claims(&na, &a)?.digest() != p.rec().q6_claims(&nb, &a)?.digest() {
            chosen.insert("Q6N", Op::Q6N(*e));
            break;
        }
    }
    // Q4: seeds at A, downstream at B
    for path in &paths {
        let seeds = p.rec().q4_seed(path, &a)?;
        let sd: Vec<Id> = sorted(seeds.iter().flat_map(|x| std::iter::once(x.1).chain(x.2)).collect());
        if !sd.is_empty() && sorted(pa.downstream(&sd, 6)?) != sorted(pb.downstream(&sd, 6)?) {
            chosen.insert("Q4", Op::Q4(path.clone()));
            break;
        }
    }
    let other = ds.params.q2_pairs[0].1.clone();
    let q2_differs = o.r.q2_edge_diff(&a, &other)?.digest() != o.r.q2_edge_diff(&b, &other)?.digest();
    let mut res = serde_json::Map::new();
    let swapper = Arc::new(std::sync::Mutex::new(p.connect_typed()?));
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
        let (ok, err) = match &got {
            Ok(d) => (*d == want, None),
            Err(e) => (false, Some(format!("{e:#}"))),
        };
        res.insert(label.to_string(), json!({"correct": ok, "error": err, "hook_fired": fired.load(std::sync::atomic::Ordering::SeqCst)}));
        Ok(ok)
    };
    let mut all = true;
    for (k, op) in &chosen {
        let want = o.digest(op, &a, &ds)?;
        let (ds2, op2, aa) = (ds.clone(), op.clone(), a.clone());
        all &= run_one(&mut p, k, &mut |p: &mut Px| Ok(call_raw(p, &op2, &aa, &ds2)?.digest().unwrap()), want)?;
    }
    if q2_differs {
        let want = o.r.q2_edge_diff(&a, &other)?.digest();
        let (aa, oo) = (a.clone(), other.clone());
        all &= run_one(&mut p, "Q2Edge", &mut |p: &mut Px| Ok(p.q2_edge_diff(&aa, &oo)?.digest()), want)?;
    }
    let _ = p.destroy();
    let kinds = chosen.len() + q2_differs as usize;
    Ok((all && kinds == 6, json!({"ops": res, "kinds_with_distinguishing_inputs": kinds})))
}

/// The control must give a wrong answer (not an error) for every one of the six kinds.
fn race_reason(d: &Value) -> bool {
    let ops = d["ops"].as_object().cloned().unwrap_or_default();
    d["kinds_with_distinguishing_inputs"] == json!(6) && ops.len() == 6 && ops.values().all(|v| v["correct"] == json!(false) && v["error"].is_null() && v["hook_fired"] == json!(true))
}

/// F4 through the production path: new category, function and host entities, and a commit whose
/// relation claims connect them; the projection learns the nodes from the delta.
fn flags_scenario(size: &str, seed: u64, legacy: bool) -> R {
    let lg = Legacy { no_node_rows: legacy, ..Default::default() };
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-flags", lg)?;
    let repo0 = ds.params.repos[0];
    let base = 9_000_000_000i64;
    let ent = |id: Id, kind: &str, key: &str| Entity { id, repo_id: repo0, kind: kind.into(), key: key.into() };
    let (cat, mid, host) = (ent(base + 1, KIND_CATEGORY, "e3-cat"), ent(base + 2, "function", "e3-fn"), ent(base + 3, KIND_HOST, "e3-host"));
    for e in [&cat, &mid, &host] {
        p.rec().insert_entity(e)?;
    }
    let mut c = ds.w2_1pct[0].clone();
    let uv = c.unit_versions[0].id;
    for (k, (s, d)) in [(cat.id, mid.id), (mid.id, host.id)].iter().enumerate() {
        c.claims.push(Claim { id: base + 10 + k as i64, key: base + 20 + k as i64, unit_version_id: Some(uv), run_id: c.run.id, subject_id: *s, predicate: "calls".into(), object_id: Some(*d), value: None, status: Status::Observed, confidence: 0.9 });
    }
    write(&mut p, &mut o, &mut tr, &c)?;
    let chk = p.check_against(&tr.main())?;
    let found = p.q5_any_leak(&tr.main())?.iter().any(|l| l.category == cat.id && l.host == host.id);
    let _ = p.destroy();
    Ok((chk["ok"] == json!(true) && found, json!({"rebuild_check": chk, "new_leak_found": found})))
}

/// F5: the second-process reader answers Q3 correctly on the delta store.
fn reader_scenario(size: &str, seed: u64, out: &Path, flat: bool) -> R {
    let (ds, mut p, mut o, tr) = setup(size, seed, "st-reader", Legacy::default())?;
    drop(p.rec().checkpoint());
    let params = out.join("tmp").join("st-reader.json");
    write_json(&params, &json!({"snap": tr.main(), "repo": ds.params.repos[0], "requirements": ds.params.requirements, "categories": ds.params.categories, "entities": ds.params.entities}))?;
    let ps = params.display().to_string();
    let mut args = vec!["reader", "--cand", "sqlite", "--sync", "full", "--store", "st-reader", "--params", &ps, "--secs", "5", "--nowait", "1"];
    if flat {
        args.extend(["--manifest", "flat"]);
    }
    let k = super::procs::spawn_child(&args)?;
    let (lines, _) = super::procs::finish(k, 60.0)?;
    let v: Value = lines.iter().rev().find_map(|(_, l)| l.strip_prefix("RESULT").and_then(|r| serde_json::from_str(r.trim()).ok())).context("no RESULT")?;
    let mut checked = 0;
    let mut wrong = 0;
    let mut empty_q3 = 0;
    for s in v["samples"].as_array().cloned().unwrap_or_default() {
        let arg = s["arg"].as_i64().unwrap_or(0);
        let op = match s["kind"].as_str() {
            Some("q3") => Op::Q3(arg),
            Some("q1_paths_6") => Op::Q1Paths(arg, 6),
            Some("q6_neighbourhood") => Op::Q6N(arg),
            _ => continue,
        };
        let snap: Vec<Id> = serde_json::from_value(s["snap"].clone())?;
        let want = o.digest(&op, &snap, &ds)?;
        let got = Digest { hash: s["digest"]["hash"].as_str().unwrap_or("").into(), rows: s["digest"]["rows"].as_u64().unwrap_or(0) };
        checked += 1;
        if got != want {
            wrong += 1;
            if matches!(op, Op::Q3(_)) && got.rows == 0 {
                empty_q3 += 1;
            }
        }
    }
    let _ = p.destroy();
    let ok = checked > 0 && wrong == 0 && v["errors"].as_array().is_some_and(|e| e.is_empty()) && v["settings"]["graph_variant"] == json!("step");
    Ok((ok, json!({"checked": checked, "wrong": wrong, "wrong_empty_q3": empty_q3, "errors": v["errors"], "settings": v["settings"]})))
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
    let mut g = crate::backends::petgraph_proj::PetgraphProj::new();
    g.build(&nodes, &edges)?;
    let built = (alloc::live() - b0) as f64;
    let est = g.est_bytes() as f64;
    let legacy = g.legacy_est_bytes() as f64;
    let mut cur = snap.clone();
    for c in ds.w2_1pct.iter().take(10) {
        let mut s2 = cur.clone();
        s2[0] = c.commit.id;
        let e_new: Vec<EdgeRow> = r.snap_edges(&s2);
        let old_ids: HashSet<Id> = r.snap_edges(&cur).into_iter().map(|e| e.claim_id).collect();
        let new_ids: HashSet<Id> = e_new.iter().map(|e| e.claim_id).collect();
        let removed: Vec<Id> = old_ids.difference(&new_ids).cloned().collect();
        let added: Vec<EdgeRow> = e_new.into_iter().filter(|e| !old_ids.contains(&e.claim_id)).collect();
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
fn sqlite_settings(size: &str, seed: u64, legacy: bool) -> R {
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

/// Retry: a failure after the commit (fatal or transient) is reported, never replayed.
fn retry_scenario(size: &str, seed: u64, legacy: bool, kind: Inject) -> R {
    let (ds, mut p, mut o, mut tr) = setup(size, seed, "st-retry", Legacy::default())?;
    let c = &ds.w2_1pct[0];
    p.fail_next_update(kind);
    let r = if legacy {
        let mut errs = BTreeMap::new();
        let r = legacy_write_retry(&mut p, c, &mut errs);
        json!({"result": r.is_ok(), "errors": errs})
    } else {
        let mut retries = 0;
        let r = write_ref(&mut p, c, tr.get(c.commit.repo_id, "main"), &mut retries);
        json!({"result": r.as_ref().map(|b| *b).map_err(|e| format!("{e:#}")), "retries": retries})
    };
    let (st, _) = super::rows::commit_state(p.rec(), c)?;
    tr.wrote(c);
    o.wrote(c);
    let _ = p.destroy();
    let errs = r["errors"].to_string();
    let replayed = errs.contains("UNIQUE") || errs.contains("duplicate");
    let reported = r["result"].to_string().contains("after commit");
    Ok((st == "whole" && !replayed && reported && r["retries"] == json!(0), json!({"run": r, "commit_state": st, "replayed": replayed})))
}

/// F13: an E3 run writes only under its output directory. Run against a *copy* of the
/// benchmark root whose `results/` is read-only (the original tree is never touched), with a
/// deliberate mismatch injected: the mismatch is recorded in the output, the run reports a
/// failed gate, and the copy's `results/` (ignored `raw/` included) is unchanged.
fn output_isolation(out: &Path, legacy: bool) -> R {
    let copy = out.join("tmp").join(if legacy { "f13-root-legacy" } else { "f13-root" });
    if copy.exists() {
        let _ = std::process::Command::new("chmod").args(["-R", "u+w"]).arg(&copy).status();
        std::fs::remove_dir_all(&copy)?;
    }
    std::fs::create_dir_all(copy.join("data"))?;
    let st = std::process::Command::new("cp").arg("-cR").arg(root().join("results")).arg(copy.join("results")).status()?;
    if !st.success() {
        bail!("copy failed");
    }
    std::os::unix::fs::symlink(root().join(".tools"), copy.join(".tools"))?;
    let results = copy.join("results");
    let before = tree_fingerprint(&results);
    let chmod = |m: &str| std::process::Command::new("chmod").args(["-R", m]).arg(&results).status();
    chmod("a-w")?;
    let exe = std::env::current_exe()?;
    let e3out = out.join("tmp").join("f13-out");
    let _ = std::fs::remove_dir_all(&e3out);
    let r = if legacy {
        std::process::Command::new(&exe).env("BENCH_ROOT", &copy).args(["run", "--size", "S", "--candidates", "sqlite", "--skip-d2", "--skip-d3"]).output()
    } else {
        std::process::Command::new(&exe).env("BENCH_ROOT", &copy).env("E3_INJECT_MISMATCH", "1").args(["e3", "run", "--size", "S", "--cand", "sqlite", "--d2-secs", "3", "--d2-idle-secs", "1", "--min-reader-samples", "10", "--out"]).arg(&e3out).output()
    };
    // the summary step too: E3's summary reads and writes only <out>; the original one writes
    // results/summary.md
    let sm = if legacy {
        std::process::Command::new(&exe).env("BENCH_ROOT", &copy).arg("summary").output()
    } else {
        std::process::Command::new(&exe).env("BENCH_ROOT", &copy).args(["e3", "summary", "--out"]).arg(&e3out).output()
    };
    chmod("u+w")?;
    let r = r?;
    let sm = sm?;
    let after = tree_fingerprint(&results);
    let unchanged = before == after;
    let stderr: String = String::from_utf8_lossy(&r.stderr).chars().rev().take(400).collect::<String>().chars().rev().collect();
    let sm_stderr: String = String::from_utf8_lossy(&sm.stderr).chars().rev().take(300).collect::<String>().chars().rev().collect();
    let denied = stderr.contains("Permission denied") || sm_stderr.contains("Permission denied");
    let summary_written = e3out.join("summary.md").exists();
    let mut mismatch_recorded = false;
    if !legacy {
        if let Ok(s) = std::fs::read_to_string(e3out.join("raw").join("S-sqlite-full-rep0.json")) {
            let v: Value = serde_json::from_str(&s)?;
            mismatch_recorded = v["failures"].as_array().is_some_and(|f| f.iter().any(|x| x.as_str().is_some_and(|x| x.contains("q3_requirement"))));
        }
    }
    // the original harness must complete its run without writing results/ to pass; it cannot
    let ok = unchanged && if legacy { r.status.success() && sm.status.success() } else { r.status.code() == Some(3) && mismatch_recorded && sm.status.success() && summary_written };
    Ok((ok, json!({"exit": r.status.code(), "summary_exit": sm.status.code(), "summary_written_under_out": summary_written, "results_copy_unchanged": unchanged, "mismatch_recorded_in_output": mismatch_recorded, "permission_denied": denied, "stderr_tail": stderr, "summary_stderr_tail": sm_stderr})))
}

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

// ---------------------------------------------------------------- PostgreSQL lifecycle (F9)

fn lifecycle_tests(t: &mut T, out: &Path) -> Result<()> {
    let bin = pg_bin()?;
    let result_of = |lines: &[(f64, String)]| lines.iter().rev().find_map(|(_, l)| l.strip_prefix("RESULT").and_then(|r| serde_json::from_str::<Value>(r.trim()).ok())).unwrap_or(json!({}));
    // (i) concurrent start: one server, both connect
    let concurrent = |nolock: bool| -> R {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        c.stop()?;
        let env: Vec<(&str, String)> = if nolock { vec![("E3_NO_START_LOCK", "1".into())] } else { vec![] };
        let ks: Vec<_> = (0..2).map(|_| super::procs::spawn_child_env(&["pg-start", "--cand", "pg", "--store", "st-life"], &env)).collect::<Result<_>>()?;
        let mut rs = vec![];
        for k in ks {
            let (lines, _) = super::procs::finish(k, 120.0)?;
            rs.push(result_of(&lines));
        }
        let started = rs.iter().filter(|r| r["start"]["action"] == json!("started")).count();
        let reused = rs.iter().filter(|r| r["start"]["action"] == json!("reused")).count();
        let errors = rs.iter().filter(|r| !r["error"].is_null()).count();
        c.destroy()?;
        Ok((started == 1 && reused == 1, json!({"results": rs, "errors": errors})))
    };
    t.row("F9 (i) concurrent start: one server, the other reuses it", "F9", concurrent(false), Some(concurrent(true)), "without the lock, one start fails", &|d| d["errors"].as_u64().unwrap_or(0) >= 1);
    // (ii) one process exits while another is mid-query
    let exit_mid_query = || -> R {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        c.stop()?;
        let mut b = super::procs::spawn_child(&["pg-start", "--cand", "pg", "--store", "st-life", "--hold", "3"])?;
        super::procs::wait_line(&mut b, "HOLDING", 120.0)?;
        let a = super::procs::spawn_child(&["pg-start", "--cand", "pg", "--store", "st-life"])?;
        let (la, _) = super::procs::finish(a, 60.0)?;
        let (lb, _) = super::procs::finish(b, 60.0)?;
        let rb = result_of(&lb);
        c.destroy()?;
        Ok((rb["hold_ok"] == json!(true), json!({"a": result_of(&la), "b": rb, "held_query_ok": rb["hold_ok"]})))
    };
    let embedded_drop = || -> R {
        let srv = crate::backends::pg::PgServer::start_new(&root(), "st-legacy-drop")?;
        let mut cl = srv.connect()?;
        let h = std::thread::spawn(move || cl.query_one("SELECT pg_sleep(3)::text", &[]).map(|_| ()).map_err(|e| e.to_string()));
        std::thread::sleep(Duration::from_millis(500));
        drop(srv);
        let r = h.join().unwrap();
        let _ = std::fs::remove_dir_all(root().join("data").join("pg-st-legacy-drop"));
        Ok((r.is_ok(), json!({"held_query_ok": r.is_ok(), "held_query": r})))
    };
    t.row("F9 (ii) a process exiting does not stop a server another process uses", "F9", exit_mid_query(), Some(embedded_drop()), "postgresql_embedded's Drop breaks the other client's query", &|d| d["held_query_ok"] == json!(false));
    // (iii) stale postmaster.pid: dead PID after kill -9, and a PID reused by another process
    let stale = |raw_pg_ctl: bool| -> R {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        let pm = c.postmaster_pid().context("no pid")?;
        super::procs::kill9(pm);
        std::thread::sleep(Duration::from_millis(500));
        let dead = if raw_pg_ctl { json!(null) } else { json!(c.ensure_running().map(|r| r.action).map_err(|e| e.to_string())) };
        c.stop()?;
        let mut sleeper = std::process::Command::new("sleep").arg("30").spawn()?;
        std::fs::write(c.data.join("postmaster.pid"), format!("{}\n{}\n", sleeper.id(), c.data.display()))?;
        let reused = if raw_pg_ctl {
            let o = std::process::Command::new(bin.join("pg_ctl")).arg("-D").arg(&c.data).args(["-w", "-t", "20", "-o"]).arg(format!("-k {} -c listen_addresses=''", c.sock.display())).arg("start").output()?;
            json!(if o.status.success() { Ok("started".to_string()) } else { Err(String::from_utf8_lossy(&o.stderr).to_string()) })
        } else {
            json!(c.ensure_running().map(|r| r.action).map_err(|e| e.to_string()))
        };
        let _ = sleeper.kill();
        let _ = std::fs::remove_file(c.data.join("postmaster.pid"));
        c.destroy()?;
        let ok = (raw_pg_ctl || dead["Ok"] == json!("started_after_stale_pid")) && reused["Ok"] == json!("started_after_stale_pid");
        Ok((ok, json!({"dead_pid": dead, "reused_pid": reused})))
    };
    t.row("F9 (iii) stale postmaster.pid (dead PID; PID reused by another process)", "F9", stale(false), Some(stale(true)), "raw pg_ctl refuses a PID reused by another process", &|d| d["reused_pid"]["Err"].is_string());
    // (iv) a planted data directory is refused, unmodified
    let planted = |legacy: bool| -> R {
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
        let (refused, detail) = if legacy {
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
            (!accepted, json!({"accepted_planted_directory": accepted, "error": r.err().map(|e| e.to_string())}))
        } else {
            let r = c.ensure_running();
            let refused = r.as_ref().err().is_some_and(|e| format!("{e:#}").contains("refusing"));
            (refused, json!({"result": r.map(|x| x.action).map_err(|e| format!("{e:#}"))}))
        };
        let after = tree_fingerprint(&c.data);
        // remove the planted directory without starting or stopping anything
        std::fs::remove_dir_all(&c.base)?;
        let _ = std::fs::remove_file(lifecycle::app_dir().join("st-planted.pgpass"));
        Ok((refused && before == after, json!({"refused": refused, "unmodified": before == after, "run": detail})))
    };
    t.row("F9 (iv) a planted data directory is refused and left unmodified", "F9", planted(false), Some(planted(true)), "postgresql_embedded accepts and runs the planted directory", &|d| d["refused"] == json!(false));
    // (iv-b) cleanup: destroy refuses a directory that is not this cluster's and leaves it intact
    let cleanup = |legacy: bool| -> R {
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
            // the original destroy: stop errors ignored, then delete
            let _ = std::process::Command::new(bin.join("pg_ctl")).arg("-D").arg(&c.data).args(["-m", "fast", "stop"]).output();
            std::fs::remove_dir_all(&c.base).map_err(anyhow::Error::from)
        } else {
            c.destroy()
        };
        let intact = c.data.exists() && tree_fingerprint(&c.data) == before;
        let refused = r.is_err();
        let _ = std::fs::remove_dir_all(&c.base);
        Ok((refused && intact, json!({"refused": refused, "intact": intact, "error": r.err().map(|e| format!("{e:#}"))})))
    };
    t.row("F9 (iv-b) destroy refuses a data directory that is not this cluster's", "F9", cleanup(false), Some(cleanup(true)), "the original destroy deletes it", &|d| d["intact"] == json!(false));
    // (v) socket only, on this cluster: no TCP listener of its postmaster, peer for local, reject
    // for host, and a connection as another role over the socket is refused
    let socket_only = || -> R {
        let c = Cluster::new("st-life", &bin);
        c.destroy()?;
        c.init()?;
        let mut s = PgStore::open_managed(c.clone(), Manifest::Delta, "st").map(|x| x.0)?;
        let set = s.effective_settings()?;
        let hba = s.rows_text("SELECT type, auth_method FROM pg_hba_file_rules ORDER BY line_number", None)?;
        let pm = c.postmaster_pid().unwrap_or(0).to_string();
        let lsof = std::process::Command::new("lsof").args(["-nP", "-a", "-p", &pm, "-iTCP", "-sTCP:LISTEN"]).output()?;
        let tcp_listeners = String::from_utf8_lossy(&lsof.stdout).lines().filter(|l| !l.starts_with("COMMAND")).count();
        let other_role = postgres::Client::configure().host_path(&c.sock).port(lifecycle::PORT).user("postgres").dbname(lifecycle::DB).connect(postgres::NoTls).is_ok();
        drop(s);
        c.destroy()?;
        let sep = crate::backends::SEP.to_string();
        let hba_ok = !hba.is_empty() && hba.iter().all(|r| r == &format!("local{sep}peer") || r == &format!("host{sep}reject"));
        Ok((set["listen_addresses"].is_empty() && tcp_listeners == 0 && hba_ok && !other_role, json!({"settings": set, "pg_hba": hba, "tcp_listeners_of_postmaster": tcp_listeners, "other_role_connected": other_role})))
    };
    t.row("F9 (v) socket only: no TCP listener of this postmaster, peer local, host rejected", "F9", socket_only(), None, "", &no_reason);
    // cold start includes the server start (F11)
    let cold_delay = |legacy: bool| -> R {
        let fx = "st-cold";
        let c = Cluster::new(fx, &bin);
        c.destroy()?;
        let ds = load_dataset("S", 42, false)?;
        c.init()?;
        let (mut s, _) = PgStore::open_managed(c.clone(), Manifest::Delta, fx)?;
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
    t.row("F11 cold start includes the server start (an injected 700 ms delay is measured)", "F11", cold_delay(false), Some(cold_delay(true)), "timing from after open misses the delay", &|d| d["difference_s"].as_f64().is_some_and(|x| x < 0.1));
    Ok(())
}

pub fn selftest(out: &Path, size: &str, seed: u64, pg: bool) -> Result<Value> {
    let mut t = T { rows: vec![] };
    out_dir(out, "tmp")?;
    let check_false = |name: &'static str| move |d: &Value| d[name] == json!(false);
    let l1 = Legacy { advance_any_child: true, ..Default::default() };
    t.row("F1/F2/F6 served ref, incremental merge, off-branch merge, bound events", "F1 F2 F6", refs_scenario(size, seed, Legacy::default()), Some(refs_scenario(size, seed, l1)), "the feature commit takes over the served snapshot", &check_false("feature commit leaves the served head"));
    t.row("G1 oracle detects a skipped update and a full rebuild reporting a plausible event", "F7 oracle", oracle_scenario(size, seed), None, "", &no_reason);
    let l3 = Legacy { split_lock: true, ..Default::default() };
    t.row("F3 ref move forced between check and read, all six graph operation kinds", "F3", race_scenario(size, seed, Legacy::default()), Some(race_scenario(size, seed, l3)), "every kind returns the other snapshot's answer (no error)", &race_reason);
    t.row("F4 production path: new category, function and host nodes from a delta keep their flags", "F4", flags_scenario(size, seed, false), Some(flags_scenario(size, seed, true)), "the new category-to-host leak is missing", &check_false("new_leak_found"));
    t.row("F5 second-process reader answers correctly on the delta store", "F5", reader_scenario(size, seed, out, false), Some(reader_scenario(size, seed, out, true)), "Q3 from the flat manifest is empty", &|d| d["wrong_empty_q3"].as_u64().unwrap_or(0) > 0);
    let probe = |len: usize, stale: bool| -> R {
        let v = super::run::d2_probe(Cand::Sqlite { sync_full: true }, size, seed, out, len, 4.0, stale)?;
        Ok((v["valid"] == json!(true) && v["failed"] == json!(false), v))
    };
    t.row("F8 D2 chain outlasts the window", "F8", probe(D2_COMMITS, false), Some(probe(40, false)), "the short chain is exhausted", &|d| d["validity"]["chain_exhausted"] == json!(true));
    t.row("F8 readers at the latest head hit the projection", "F8", probe(D2_COMMITS, false), Some(probe(D2_COMMITS, true)), "a snapshot fixed before the phase falls back to SQL", &|d| d["validity"]["projection_hit_share"].as_f64().is_some_and(|x| x < 0.99));
    t.row("F10 SQLite settings on every connection; checkpoint truncates the WAL", "F10", sqlite_settings(size, seed, false), Some(sqlite_settings(size, seed, true)), "the original connection runs synchronous=NORMAL", &|d| d["main"]["synchronous"] != json!("2"));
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
    t.row("F12 projection memory: calibrated counter, estimate within 2% (size M)", "F12", mf, Some(ml), "the original estimate is off by more than 2%", &|d| d["legacy_error"].as_f64().is_some_and(|x| x.abs() > 0.02));
    t.row("F13 output only under --out; a deliberate mismatch is recorded; the results copy is unchanged", "F13", output_isolation(out, false), Some(output_isolation(out, true)), "the original harness fails writing into results/", &|d| d["permission_denied"] == json!(true));
    let replay = |d: &Value| d["replayed"] == json!(true);
    t.row("retry: a fatal failure after the commit is reported, never replayed", "retry", retry_scenario(size, seed, false, Inject::Fatal), Some(retry_scenario(size, seed, true, Inject::Fatal)), "the original loop replays the committed write", &replay);
    t.row("retry: a transient failure after the commit is reported, never replayed", "retry", retry_scenario(size, seed, false, Inject::Transient), Some(retry_scenario(size, seed, true, Inject::Transient)), "the original loop replays the committed write", &replay);
    let crash = |ack_before: bool| -> R {
        let v = super::procs::crash_one(Cand::Sqlite { sync_full: true }, size, seed, out, "in_tx", ack_before)?;
        Ok((v["ok"] == json!(true), v))
    };
    super::run::fixture(Cand::Sqlite { sync_full: true }, size, seed)?;
    t.row("crash oracle: an acknowledged write that was lost is detected (ack-before-commit control)", "P8 oracle", crash(false), Some(crash(true)), "the lost acknowledged write is reported", &|d| d["problems"].as_array().is_some_and(|p| p.iter().any(|x| x.as_str().is_some_and(|s| s.contains("lost")))));
    // R1c controls: write-window budget, orphan rows, per-cell P9 failure
    let budget_test = |legacy: bool| -> R {
        let all: Vec<Value> = (0..180).map(|i| { let k = ["q3", "q1_paths_6", "q6_neighbourhood"][i % 3]; json!({"kind": k, "start_ms": 1000.0 + i as f64}) }).collect();
        let picked = super::procs::budget(&all, (0.0, 1e9), 60, legacy);
        Ok((picked.len() >= super::run::MIN_VERIFIED, json!({"eligible_picked": picked.len()})))
    };
    t.row("D2 budget: verifiable kinds are filtered before the write-window budget", "D2 (R1c)", budget_test(false), Some(budget_test(true)), "a Q3-first window selects no verifiable answer", &|d| d["eligible_picked"] == json!(0));
    let orphan = |legacy: bool| -> R {
        let v = super::procs::crash_one_x(Cand::Sqlite { sync_full: true }, size, seed, out, "in_tx", false, true, legacy)?;
        let flagged = v["problems"].as_array().is_some_and(|p| p.iter().any(|x| x.as_str().is_some_and(|s| s.contains("never submitted"))));
        Ok((flagged, json!({"orphan_flagged": flagged, "problems": v["problems"]})))
    };
    t.row("crash oracle: an orphan status-history row of a never-submitted commit is found", "P8 (R1c)", orphan(false), Some(orphan(true)), "the commit-id presence check misses the orphan", &|d| d["orphan_flagged"] == json!(false));
    let cold_cells = |legacy: bool| -> R {
        let mut m = serde_json::Map::new();
        m.insert("server_stopped/q1".into(), json!({"gated": true, "failed": false}));
        m.insert("server_running/q1".into(), json!({"gated": false, "failed": true, "over_120_s": 1}));
        let ok = super::procs::cold_ok(&m, legacy);
        Ok((ok, json!({"action_ok": ok})))
    };
    t.row("P9: a slow call in an information-only cell fails only that cell", "P9 (R1c)", cold_cells(false), Some(cold_cells(true)), "the slow information cell fails the gated action", &|d| d["action_ok"] == json!(false));
    if pg {
        lifecycle_tests(&mut t, out)?;
        super::run::fixture(Cand::Pg, size, seed)?;
        let cl = |c: Cand| -> R {
            let v = super::procs::cli(c, size, seed, &out.join("selftest-cli"), 2, &[2], 0)?;
            Ok((v["g2_pass"] == json!(true), json!({"failures": v["failures"], "conflict_ok": v["conflict"]["ok"], "observer_ok": v["observer"]["ok"]})))
        };
        t.row("P7 smoke (SQLite): CLI rounds, same-ref conflict, already-open observer", "P7", cl(Cand::Sqlite { sync_full: true }), None, "", &no_reason);
        t.row("P7 smoke (PostgreSQL): first-after-stop and retained rounds, conflict, observer", "P7", cl(Cand::Pg), None, "", &no_reason);
    }
    let all_valid = t.rows.iter().all(|r| r["valid"] == json!(true));
    let res = json!({"size": size, "seed": seed, "all_valid": all_valid, "tests": t.rows, "env": env_meta()});
    write_json(&out.join("selftest").join("selftest.json"), &res)?;
    Ok(res)
}
