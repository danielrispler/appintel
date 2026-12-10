//! E3 process tests: the CLI-shaped test (P7), the crash test (P8) and cold start (P9).
//! Each clones the candidate's fixture (`e3 fixture`), drives child processes and verifies
//! their results against the reference outside every timed region.

use super::*;
use crate::with_rec;
use crate::harness::Op;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

pub struct Kid {
    pub child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<(f64, String)>,
    pub spawned_ms: f64,
    pub lines: Vec<(f64, String)>,
}

pub fn spawn_child(args: &[&str]) -> Result<Kid> {
    spawn_child_env(args, &[])
}

pub fn spawn_child_env(args: &[&str], env: &[(&str, String)]) -> Result<Kid> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("e3-child").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let spawned_ms = epoch_ms();
    let mut child = cmd.spawn()?;
    let out = child.stdout.take().unwrap();
    let stdin = child.stdin.take();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines() {
            let Ok(l) = l else { break };
            if tx.send((epoch_ms(), l)).is_err() {
                break;
            }
        }
    });
    Ok(Kid { child, stdin, rx, spawned_ms, lines: vec![] })
}

/// Wait for a line starting with `prefix`; returns (receipt epoch ms, rest of the line).
pub fn wait_line(k: &mut Kid, prefix: &str, timeout_s: f64) -> Result<(f64, String)> {
    let until = Instant::now() + Duration::from_secs_f64(timeout_s);
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match k.rx.recv_timeout(left) {
            Ok((t, l)) => {
                k.lines.push((t, l.clone()));
                if let Some(rest) = l.strip_prefix(prefix) {
                    return Ok((t, rest.trim().to_string()));
                }
            }
            Err(_) => bail!("timeout or exit waiting for {prefix}; lines so far {:?}", k.lines),
        }
    }
}

pub fn send(k: &mut Kid, w: &str) -> Result<()> {
    let s = k.stdin.as_mut().context("stdin closed")?;
    writeln!(s, "{w}")?;
    s.flush()?;
    Ok(())
}

/// Every remaining line until the child exits, then its exit status.
pub fn finish(mut k: Kid, timeout_s: f64) -> Result<(Vec<(f64, String)>, Option<i32>)> {
    drop(k.stdin.take());
    let until = Instant::now() + Duration::from_secs_f64(timeout_s);
    loop {
        match k.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(l) => k.lines.push(l),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {
                let _ = k.child.kill();
                break;
            }
        }
    }
    let st = k.child.wait()?;
    Ok((k.lines, st.code()))
}

pub fn kill9(pid: u32) {
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
}

fn result_of(lines: &[(f64, String)], prefix: &str) -> Option<(f64, Value)> {
    lines.iter().rev().find_map(|(t, l)| l.strip_prefix(prefix).and_then(|r| serde_json::from_str(r.trim()).ok().map(|v| (*t, v))))
}

pub fn collect_reader(k: Kid, w_start: f64, w_end: f64) -> Result<Value> {
    let (lines, code) = finish(k, 120.0)?;
    let Some((_, v)) = result_of(&lines, "RESULT") else { return Ok(json!({"error": "no result", "exit": code})) };
    let trace: Vec<(String, f64, f64)> = serde_json::from_value(v["trace"].clone()).unwrap_or_default();
    let during: Vec<f64> = trace.iter().filter(|t| t.1 >= w_start && t.1 <= w_end).map(|t| t.2).collect();
    Ok(json!({"process_class": "second process, SQL (step), configured manifest", "during_writes": stats_raw(&during), "errors": v["errors"], "settings": v["settings"], "samples": v["samples"], "exit": code}))
}

fn base_params(ds: &Dataset) -> Value {
    json!({"snap": ds.snap_hist, "repo": ds.params.repos[0], "requirement": ds.params.requirements[0], "entity": ds.params.entities[0], "category": ds.params.categories[0]})
}

fn digest_of(v: &Value) -> Option<Digest> {
    Some(Digest { hash: v["hash"].as_str()?.to_string(), rows: v["rows"].as_u64()? })
}

// ---------------------------------------------------------------- P7 CLI-shaped

struct Round {
    results: Vec<Value>,
    failures: Vec<String>,
}

/// Launch `n` cli-op children together: all report READY, then all get GO.
#[allow(clippy::too_many_arguments)]
fn cli_round(cand: Cand, store: &str, n: usize, write: bool, payload: &Path, idxs: &[usize], params: &[PathBuf]) -> Result<Round> {
    let mut kids = vec![];
    for i in 0..n {
        let mut args: Vec<String> = vec!["cli-op".into(), "--cand".into(), cand.short().into(), "--sync".into(), cand.sync_arg().into(), "--store".into(), store.into(), "--params".into(), params[i].display().to_string()];
        if write {
            args.extend(["--mode".into(), "write".into(), "--payload".into(), payload.display().to_string(), "--idx".into(), idxs[i].to_string()]);
        }
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        kids.push(spawn_child(&a)?);
    }
    let mut ready = vec![];
    for k in kids.iter_mut() {
        let (_, r) = wait_line(k, "READY", 300.0)?;
        ready.push(serde_json::from_str::<Value>(&r)?);
    }
    for k in kids.iter_mut() {
        send(k, "GO")?;
    }
    let mut round = Round { results: vec![], failures: vec![] };
    for (i, k) in kids.into_iter().enumerate() {
        let spawned = k.spawned_ms;
        let (lines, code) = finish(k, 300.0)?;
        let mut r = result_of(&lines, "RESULT").map(|x| x.1).unwrap_or_else(|| json!({"error": "no RESULT line"}));
        r["exit"] = json!(code);
        r["spawned_ms"] = json!(spawned);
        let rc = r.clone();
        let g = |k: &str| rc[k].as_f64().unwrap_or(f64::NAN);
        r["spawn_to_main_s"] = json!((g("t_main_ms") - spawned) / 1e3);
        r["spawn_to_ready_s"] = json!((g("t_ready_ms") - spawned) / 1e3);
        r["go_to_answer_s"] = json!((g("t_answer_ms") - g("t_go_ms")) / 1e3);
        r["user_visible_s"] = json!((g("t_main_ms") - spawned + g("t_answer_ms") - g("t_go_ms")) / 1e3);
        if code != Some(0) || !r["error"].is_null() {
            round.failures.push(format!("process {i}: exit {code:?} {}", r["error"]));
        }
        let _ = &ready;
        round.results.push(r);
    }
    Ok(round)
}

pub fn cli(cand: Cand, size: &str, seed: u64, out: &Path, rounds: usize, ns: &[usize]) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    for c in &ds.history {
        o.wrote(c);
    }
    let tmp = out_dir(out, "tmp")?;
    let small = tmp.join(format!("cli-small-{size}.json"));
    let stress = tmp.join(format!("cli-stress-{size}.json"));
    let pair = tmp.join(format!("cli-pair-{size}.json"));
    write_payload(&small, &ds.cli_small)?;
    write_payload(&stress, &ds.cli_stress)?;
    write_payload(&pair, &ds.cli_main_pair)?;
    let fx = fixture_name(cand, size);
    let store = format!("cli-{}-{size}", cand.short());
    let base = base_params(&ds);
    let mut next = 0usize;
    let mut blocks = vec![];
    let mut failures: Vec<String> = vec![];
    let mut verify = |o: &mut Oracle, rs: &[Value], write: bool, cs: &[&CommitWrite], failures: &mut Vec<String>| -> Result<()> {
        for (i, r) in rs.iter().enumerate() {
            if !r["error"].is_null() || r["exit"] != json!(0) {
                continue;
            }
            let snap: Vec<Id> = serde_json::from_value(r["snap"].clone()).unwrap_or_default();
            if write {
                o.wrote(cs[i]);
            }
            // Q6 neighbourhood depends on the snapshot only: checked for every process.
            let want6 = o.digest(&Op::Q6N(ds.params.entities[0]), &snap, &ds)?;
            if digest_of(&r["q6"]) != Some(want6) {
                failures.push(format!("q6 mismatch at {snap:?}"));
            }
            // Q3 also depends on which claims exist: checked in the query-only phase, after
            // every write of the round has finished.
            if !write {
                let want3 = o.digest(&Op::Q3(ds.params.requirements[0]), &snap, &ds)?;
                if digest_of(&r["q3"]) != Some(want3) {
                    failures.push(format!("q3 mismatch at {snap:?}"));
                }
            }
        }
        Ok(())
    };
    for &n in ns {
        clone_fixture(cand, &fx, &store)?;
        for round in 0..rounds {
            let state = if cand == Cand::Pg && round == 0 { "server stopped (first invocation after stop)" } else if cand == Cand::Pg { "server running (retained after exit)" } else { "no server" };
            let idxs: Vec<usize> = (next..next + n).collect();
            next += n;
            let cs: Vec<&CommitWrite> = idxs.iter().map(|i| &ds.cli_small[*i]).collect();
            let ps: Vec<PathBuf> = (0..n)
                .map(|i| {
                    let p = tmp.join(format!("cli-params-{n}-{round}-{i}.json"));
                    let mut v = base.clone();
                    v["expected_old"] = Value::Null;
                    write_json(&p, &v).map(|_| p)
                })
                .collect::<Result<_>>()?;
            let w = cli_round(cand, &store, n, true, &small, &idxs, &ps)?;
            verify(&mut o, &w.results, true, &cs, &mut failures)?;
            failures.extend(w.failures.iter().cloned());
            // the query-only invocations read the heads just written
            let qs: Vec<PathBuf> = w
                .results
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let p = tmp.join(format!("cli-qparams-{n}-{round}-{i}.json"));
                    let mut v = base.clone();
                    v["snap"] = r["snap"].clone();
                    write_json(&p, &v).map(|_| p)
                })
                .collect::<Result<_>>()?;
            let q = cli_round(cand, &store, n, false, &small, &idxs, &qs)?;
            verify(&mut o, &q.results, false, &cs, &mut failures)?;
            failures.extend(q.failures.iter().cloned());
            blocks.push(json!({"n": n, "round": round, "server": state, "write": w.results, "query": q.results}));
        }
        // every commit of the block present, every branch ref at its commit
        with_rec!(cand, &store, false, |rec, _open| {
            let mut rec = rec;
            for i in (next - rounds * n)..next {
                let c = &ds.cli_small[i];
                let pr = rec.presence(c)?;
                if !pr.whole(c) || rec.ref_get(c.commit.repo_id, &c.ref_name)? != Some(c.commit.id) {
                    failures.push(format!("commit {} not wholly present or ref not moved", c.commit.id));
                }
            }
        });
        remove_store(cand, &store)?;
    }
    // same-ref conflict: two processes advance `main` from the same parent
    clone_fixture(cand, &fx, &store)?;
    let ps: Vec<PathBuf> = (0..2)
        .map(|i| {
            let p = tmp.join(format!("cli-conflict-{i}.json"));
            let mut v = base.clone();
            v["expected_old"] = json!(ds.snap_hist[0]);
            write_json(&p, &v).map(|_| p)
        })
        .collect::<Result<_>>()?;
    let cr = cli_round(cand, &store, 2, true, &pair, &[0, 1], &ps)?;
    let winners: Vec<usize> = cr.results.iter().enumerate().filter(|(_, r)| r["committed"] == json!(true)).map(|(i, _)| i).collect();
    let mut conflict = json!({"results": cr.results, "winners": winners});
    let conflict_ok = cr.failures.is_empty() && winners.len() == 1 && {
        let w = winners[0];
        let mut ok = false;
        with_rec!(cand, &store, false, |rec, _open| {
            let mut rec = rec;
            let head = rec.ref_get(ds.params.repos[0], "main")?;
            let loser = rec.presence(&ds.cli_main_pair[1 - w])?;
            ok = head == Some(ds.cli_main_pair[w].commit.id) && loser.absent();
        });
        ok
    };
    conflict["ok"] = json!(conflict_ok);
    if !conflict_ok {
        failures.push("same-ref conflict".into());
    }
    remove_store(cand, &store)?;
    // an already-open reader with a projection observes another process's commit
    clone_fixture(cand, &fx, &store)?;
    let bp = tmp.join("cli-observer.json");
    write_json(&bp, &base)?;
    let mut ob = spawn_child(&["observer", "--cand", cand.short(), "--sync", cand.sync_arg(), "--store", &store, "--params", &bp.display().to_string()])?;
    wait_line(&mut ob, "READY", 300.0)?;
    let wp = tmp.join("cli-observer-writer.json");
    let mut v = base.clone();
    v["expected_old"] = json!(ds.snap_hist[0]);
    write_json(&wp, &v)?;
    let wr = cli_round(cand, &store, 1, true, &pair, &[0], &[wp])?;
    send(&mut ob, "COMMITTED")?;
    let (lines, code) = finish(ob, 120.0)?;
    let obs = result_of(&lines, "RESULT").map(|x| x.1).unwrap_or_else(|| json!({"error": "no RESULT", "exit": code}));
    let mut snap = ds.snap_hist.clone();
    snap[0] = ds.cli_main_pair[0].commit.id;
    let ok = obs["snap"] == json!(snap)
        && digest_of(&obs["q1"]) == Some(o.digest(&Op::Q1Paths(ds.params.categories[0], 6), &snap, &ds)?)
        && digest_of(&obs["q6"]) == Some(o.digest(&Op::Q6N(ds.params.entities[0]), &snap, &ds)?)
        && obs["fallbacks"] == json!(0)
        && obs["hits"].as_u64().unwrap_or(0) >= 2
        && obs["rebuild_check"]["ok"] == json!(true)
        && wr.failures.is_empty();
    if !ok {
        failures.push("observer".into());
    }
    let observer = json!({"writer": wr.results, "observer": obs, "ok": ok});
    remove_store(cand, &store)?;
    // the named stress case (not gated): eight 1%-of-files writes at once
    clone_fixture(cand, &fx, &store)?;
    let ps: Vec<PathBuf> = (0..ds.cli_stress.len().min(8))
        .map(|i| {
            let p = tmp.join(format!("cli-stress-{i}.json"));
            write_json(&p, &base).map(|_| p)
        })
        .collect::<Result<_>>()?;
    let n = ps.len();
    let st = cli_round(cand, &store, n, true, &stress, &(0..n).collect::<Vec<_>>(), &ps)?;
    remove_store(cand, &store)?;
    let res = json!({
        "candidate": cand.label(), "size": size, "rounds": rounds, "ns": ns, "blocks": blocks,
        "conflict": conflict, "observer": observer,
        "stress_1pct": {"results": st.results, "failures": st.failures},
        "failures": failures, "g2_pass": failures.is_empty(),
    });
    write_json(&out.join("cli").join(format!("{size}-{}-{}.json", cand.short(), cand.sync_arg())), &res)?;
    Ok(res)
}

// ---------------------------------------------------------------- P8 crash

/// Run one crash trial and check the store against the journal of submitted payloads.
#[allow(clippy::too_many_arguments)]
fn crash_trial(cand: Cand, ds: &Dataset, o: &mut Oracle, fx: &str, store: &str, payload: &Path, variant: &str, point: &str, kill_at: (usize, u64), ack_before: bool) -> Result<Value> {
    clone_fixture(cand, fx, store)?;
    let chain = &ds.crash_chain;
    let mut env: Vec<(&str, String)> = vec![];
    let det = chain[3].commit.id;
    match point {
        "in_tx" => env.push(("E3_PAUSE_BEFORE_COMMIT", det.to_string())),
        "after_commit_before_ack" => env.push(("E3_PAUSE_AFTER_COMMIT", det.to_string())),
        _ => {}
    }
    if ack_before {
        env.push(("E3_ACK_BEFORE_COMMIT", "1".into()));
    }
    let old = ds.snap_hist[0].to_string();
    let mut k = spawn_child_env(&["crash-writer", "--cand", cand.short(), "--sync", cand.sync_arg(), "--store", store, "--payload", &payload.display().to_string(), "--expected_old", &old], &env)?;
    wait_line(&mut k, "READY", 300.0)?;
    send(&mut k, "GO")?;
    match point {
        "in_tx" => {
            wait_line(&mut k, "INTX", 120.0)?;
        }
        "after_commit_before_ack" => {
            wait_line(&mut k, "COMMITTED", 120.0)?;
        }
        _ => {
            // seeded random point inside the burst: after the k-th acknowledgement plus a random
            // sub-commit delay, so the next commit is in flight
            for _ in 0..kill_at.0 {
                wait_line(&mut k, "ACK", 120.0)?;
            }
            std::thread::sleep(Duration::from_micros(kill_at.1));
        }
    }
    let pm = if cand == Cand::Pg { Cluster::new(store, &pg_bin()?).postmaster_pid() } else { None };
    let child_pid = k.child.id();
    match variant {
        "kill_writer" => kill9(child_pid),
        "kill_postmaster" => {
            if let Some(p) = pm {
                kill9(p);
            }
            std::thread::sleep(Duration::from_millis(200));
            kill9(child_pid);
        }
        "kill_both" => {
            if let Some(p) = pm {
                kill9(p);
            }
            kill9(child_pid);
        }
        _ => bail!("unknown variant"),
    }
    let (lines, _) = finish(k, 30.0)?;
    let acked: Vec<Id> = lines.iter().filter_map(|(_, l)| l.strip_prefix("ACK ").and_then(|x| x.trim().parse().ok())).collect();
    // recovery: a fresh process opens the store and answers Q3
    let bp = std::env::temp_dir().join(format!("e3-crash-params-{store}.json"));
    write_json(&bp, &base_params(ds))?;
    let t = Instant::now();
    let mut cold = spawn_child(&["cold", "--cand", cand.short(), "--sync", cand.sync_arg(), "--store", store, "--mode", "q3", "--params", &bp.display().to_string()])?;
    let rec_ok = wait_line(&mut cold, "ANSWER", 300.0);
    let recovery_s = t.elapsed().as_secs_f64();
    let _ = finish(cold, 30.0);
    // the oracle: journal = the submitted chain, in order
    let mut problems: Vec<String> = vec![];
    let mut last_whole: Option<Id> = None;
    let mut integrity = json!(null);
    with_rec!(cand, store, false, |rec, _open| {
        let mut rec = rec;
        let mut seen_absent = false;
        for (i, c) in chain.iter().enumerate() {
            let pr = rec.presence(c)?;
            let is_acked = acked.contains(&c.commit.id);
            let whole = pr.whole(c);
            if whole {
                if seen_absent {
                    problems.push(format!("commit {i} present after an absent one"));
                }
                let got: HashSet<Id> = rec.snapshot_uvs(&[c.commit.id])?.into_iter().collect();
                let want: HashSet<Id> = o.r.manifest_of(c.commit.id).iter().cloned().collect();
                if got != want {
                    problems.push(format!("commit {i}: manifest differs"));
                }
                let st = rec.claim_status(&c.claims.iter().map(|x| x.id).collect::<Vec<_>>())?;
                if c.claims.iter().any(|x| st.get(&x.id) != Some(&x.status)) {
                    problems.push(format!("commit {i}: claim status differs"));
                }
                last_whole = Some(c.commit.id);
            } else if pr.absent() {
                seen_absent = true;
                if is_acked {
                    problems.push(format!("acknowledged commit {i} ({}) lost", c.commit.id));
                }
            } else {
                problems.push(format!("commit {i} partially present: {pr:?}"));
            }
        }
        let head = rec.ref_get(ds.params.repos[0], "main")?;
        let want = last_whole.or(Some(ds.snap_hist[0]));
        if head != want {
            problems.push(format!("main ref {head:?}, journal says {want:?}"));
        }
        integrity = match cand {
            Cand::Sqlite { .. } => {
                let c = rusqlite::Connection::open(sqlite_path(store)?)?;
                json!(c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))?)
            }
            Cand::Pg => {
                let cl = Cluster::new(store, &pg_bin()?);
                let mut pc = cl.connect()?;
                pc.batch_execute("CREATE EXTENSION IF NOT EXISTS amcheck")?;
                let out = Command::new(cl.bin.join("pg_amcheck")).arg("-h").arg(&cl.sock).args(["-p", &lifecycle::PORT.to_string(), "-U", &cl.user, "-d", lifecycle::DB, "--heapallindexed"]).output()?;
                json!({"pg_amcheck_exit": out.status.code(), "stdout": String::from_utf8_lossy(&out.stdout), "stderr": String::from_utf8_lossy(&out.stderr)})
            }
        };
    });
    let integrity_ok = integrity == json!("ok") || integrity["pg_amcheck_exit"] == json!(0);
    if !integrity_ok {
        problems.push("integrity check failed".into());
    }
    if rec_ok.is_err() {
        problems.push(format!("recovery failed: {:?}", rec_ok.err()));
    }
    remove_store(cand, store)?;
    // a kill after the whole chain was written tests nothing: the trial is invalid (S3)
    let valid = acked.len() < chain.len();
    Ok(json!({"variant": variant, "kill_point": point, "kill_after_ack": kill_at.0, "extra_delay_us": kill_at.1, "valid": valid, "acked": acked.len(), "last_whole": last_whole, "recovery_s": recovery_s, "integrity": integrity, "problems": problems, "ok": problems.is_empty()}))
}

pub fn crash(cand: Cand, size: &str, seed: u64, out: &Path, random_trials: usize) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    let tmp = out_dir(out, "tmp")?;
    let payload = tmp.join(format!("crash-chain-{size}.json"));
    write_payload(&payload, &ds.crash_chain)?;
    let fx = fixture_name(cand, size);
    let store = format!("crash-{}-{size}", cand.short());
    let variants: &[&str] = if cand == Cand::Pg { &["kill_writer", "kill_postmaster", "kill_both"] } else { &["kill_writer"] };
    let mut rng = Rng::new(seed ^ 0xC4A5);
    let mut trials = vec![];
    for v in variants {
        for point in ["in_tx", "after_commit_before_ack"] {
            trials.push(crash_trial(cand, &ds, &mut o, &fx, &store, &payload, v, point, (0, 0), false)?);
        }
        for _ in 0..random_trials {
            let k = rng.range(3, ds.crash_chain.len() - 20);
            let us = rng.range(0, 5000) as u64;
            trials.push(crash_trial(cand, &ds, &mut o, &fx, &store, &payload, v, "random", (k, us), false)?);
        }
    }
    let failures: Vec<String> = trials.iter().filter(|t| t["ok"] != json!(true)).map(|t| t.to_string()).collect();
    let invalid = trials.iter().filter(|t| t["valid"] != json!(true)).count();
    let rec: Vec<f64> = trials.iter().filter_map(|t| t["recovery_s"].as_f64()).collect();
    let res = json!({"candidate": cand.label(), "size": size, "trials": trials, "recovery": stats_raw(&rec), "failures": failures, "invalid_trials": invalid, "g3_pass": failures.is_empty() && invalid == 0,
        "claim": "process crashes only; no failure observed in these trials is not a guarantee"});
    write_json(&out.join("crash").join(format!("{size}-{}-{}.json", cand.short(), cand.sync_arg())), &res)?;
    Ok(res)
}

/// One crash trial for the self-test (negative control of the oracle).
pub fn crash_one(cand: Cand, size: &str, seed: u64, out: &Path, point: &str, ack_before: bool) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    let tmp = out_dir(out, "tmp")?;
    let payload = tmp.join(format!("crash-chain-{size}.json"));
    write_payload(&payload, &ds.crash_chain)?;
    crash_trial(cand, &ds, &mut o, &fixture_name(cand, size), &format!("crashst-{}", cand.short()), &payload, "kill_writer", point, (0, 0), ack_before)
}

// ---------------------------------------------------------------- P9 cold start

pub fn cold_once(cand: Cand, store: &str, mode: &str, params: &Path, env: &[(&str, String)]) -> Result<Value> {
    let mut k = spawn_child_env(&["cold", "--cand", cand.short(), "--sync", cand.sync_arg(), "--store", store, "--mode", mode, "--params", &params.display().to_string()], env)?;
    let spawned = k.spawned_ms;
    let (t, rest) = wait_line(&mut k, "ANSWER", 300.0)?;
    let _ = finish(k, 30.0);
    let mut v: Value = serde_json::from_str(&rest)?;
    v["spawn_to_answer_s"] = json!((t - spawned) / 1e3);
    v["open_to_answer_s"] = json!((v["t_answer_ms"].as_f64().unwrap_or(0.0) - v["t_open_ms"].as_f64().unwrap_or(0.0)) / 1e3);
    Ok(v)
}

pub fn cold(cand: Cand, size: &str, seed: u64, out: &Path, reps: usize) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    for c in &ds.history {
        o.wrote(c);
    }
    let tmp = out_dir(out, "tmp")?;
    let bp = tmp.join(format!("cold-params-{size}.json"));
    write_json(&bp, &base_params(&ds))?;
    let store = format!("cold-{}-{size}", cand.short());
    clone_fixture(cand, &fixture_name(cand, size), &store)?;
    let cluster = if cand == Cand::Pg { Some(Cluster::new(&store, &pg_bin()?)) } else { None };
    let mut cells = serde_json::Map::new();
    let mut wrong = 0;
    let states: &[&str] = if cand == Cand::Pg { &["server_stopped", "server_running"] } else { &["no_server"] };
    for state in states {
        for mode in ["q3", "q1"] {
            let mut runs = vec![];
            for _ in 0..reps {
                if let Some(c) = &cluster {
                    if *state == "server_stopped" {
                        c.stop()?;
                    } else {
                        c.ensure_running()?;
                    }
                }
                let v = cold_once(cand, &store, mode, &bp, &[])?;
                let snap: Vec<Id> = serde_json::from_value(v["snap"].clone()).unwrap_or_default();
                let op = if mode == "q1" { Op::Q1Paths(ds.params.categories[0], 6) } else { Op::Q3(ds.params.requirements[0]) };
                if digest_of(&v["digest"]) != Some(o.digest(&op, &snap, &ds)?) {
                    wrong += 1;
                }
                runs.push(v);
            }
            let t: Vec<f64> = runs.iter().filter_map(|r| r["spawn_to_answer_s"].as_f64()).collect();
            let mut st = stats_raw(&t);
            st["runs"] = json!(runs);
            st["gated"] = json!(mode == "q1" && *state != "server_running");
            cells.insert(format!("{state}/{mode}"), st);
        }
    }
    // the idle server's cost under the retention policy (server left running)
    let mut idle = json!(null);
    if let Some(c) = &cluster {
        c.ensure_running()?;
        std::thread::sleep(Duration::from_secs(2));
        let pid = c.postmaster_pid().unwrap_or(0);
        let cpu = |pid: u32| -> f64 {
            let o = Command::new("ps").args(["-o", "time=", "-g", &pid.to_string()]).output().ok();
            o.map(|o| String::from_utf8_lossy(&o.stdout).lines().filter_map(parse_cpu).sum()).unwrap_or(0.0)
        };
        let c0 = cpu(pid);
        std::thread::sleep(Duration::from_secs(10));
        let c1 = cpu(pid);
        let mut sys = sysinfo::System::new().expect("sysinfo");
        let (_, rss) = crate::harness::rss(&[pid], &mut sys);
        idle = json!({"rss_bytes_postmaster_and_children": rss, "cpu_s_over_10s": c1 - c0, "note": "RSS sums shared memory more than once"});
        c.stop()?;
    }
    remove_store(cand, &store)?;
    let res = json!({"candidate": cand.label(), "size": size, "reps": reps, "cells": cells, "wrong_answers": wrong, "idle_server": idle,
        "quantile_rule": "nearest rank; with 20 runs p95 is the 19th value"});
    write_json(&out.join("coldstart").join(format!("{size}-{}-{}.json", cand.short(), cand.sync_arg())), &res)?;
    Ok(res)
}

fn parse_cpu(s: &str) -> Option<f64> {
    // [[dd-]hh:]mm:ss.cc
    let s = s.trim();
    let mut total = 0.0;
    for part in s.split(':') {
        total = total * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(total)
}

// ---------------------------------------------------------------- P10 install

/// First runs through the intended path (postgresql_embedded's download into an empty
/// directory, as the CLI would do), footprint, signing and Gatekeeper status, archive size.
pub fn install(out: &Path, runs: usize) -> Result<Value> {
    let mut rs = vec![];
    let mut bin_dir = None;
    for i in 0..runs {
        let dir = lifecycle::app_dir().join(format!("install-{i}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let mut st = postgresql_embedded::Settings::new();
        st.version = postgresql_embedded::VersionReq::parse("=17.12.0")?;
        st.installation_dir = dir.join("inst");
        st.data_dir = dir.join("data");
        st.password_file = dir.join("pgpass");
        st.port = std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        st.temporary = false;
        st.configuration.insert("listen_addresses".into(), "localhost".into());
        let t = Instant::now();
        let mut pg = postgresql_embedded::blocking::PostgreSQL::new(st.clone());
        let r = pg.setup().and_then(|_| pg.start());
        let setup_s = t.elapsed().as_secs_f64();
        let q = r.as_ref().ok().map(|_| {
            postgres::Client::connect(&format!("host=localhost port={} user=postgres password={} dbname=postgres", st.port, st.password), postgres::NoTls).and_then(|mut c| c.query_one("SELECT 1", &[]).map(|_| ()))
        });
        let first_query_s = t.elapsed().as_secs_f64();
        let _ = pg.stop();
        let inst = pg.settings().installation_dir.clone();
        if bin_dir.is_none() {
            bin_dir = lifecycle::find_bin(&inst).ok();
        }
        rs.push(json!({"run": i, "setup_and_start_s": setup_s, "first_query_s": first_query_s, "ok": r.is_ok() && matches!(q, Some(Ok(()))), "error": r.err().map(|e| e.to_string()), "installed_bytes": crate::backends::dir_size(&dir.join("inst"))}));
    }
    let sh = |cmd: &str, args: &[&str]| -> Value {
        match Command::new(cmd).args(args).output() {
            Ok(o) => json!({"exit": o.status.code(), "stdout": String::from_utf8_lossy(&o.stdout), "stderr": String::from_utf8_lossy(&o.stderr)}),
            Err(e) => json!({"error": e.to_string()}),
        }
    };
    let mut signing = json!(null);
    if let Some(b) = &bin_dir {
        let p = b.join("postgres").display().to_string();
        signing = json!({"binary": p, "xattr": sh("xattr", &["-l", &p]), "codesign": sh("codesign", &["-dv", "--verbose=4", &p]), "spctl": sh("spctl", &["-a", "-vv", "-t", "exec", &p])});
    }
    let assets = sh("gh", &["release", "view", "17.12.0", "-R", "theseus-rs/postgresql-binaries", "--json", "assets", "--jq", ".assets[] | select(.name | test(\"aarch64-apple-darwin\")) | {name, size, digest}"]);
    let sqlite_lib: Vec<Value> = std::fs::read_dir(root().join("target").join("release").join("build"))
        .map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("libsqlite3-sys")).filter_map(|e| std::fs::metadata(e.path().join("out").join("libsqlite3.a")).ok().map(|m| json!(m.len()))).collect())
        .unwrap_or_default();
    for i in 0..runs {
        let _ = std::fs::remove_dir_all(lifecycle::app_dir().join(format!("install-{i}")));
    }
    let res = json!({"runs": rs, "signing": signing, "archive_assets": assets, "sqlite_static_library_bytes_upper_bound": sqlite_lib,
        "note": "first run = postgresql_embedded download + extract + initdb + start + first query, into an empty directory, as a normal user"});
    write_json(&out.join("install").join("install.json"), &res)?;
    Ok(res)
}
