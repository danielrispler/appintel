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
pub fn finish(k: Kid, timeout_s: f64) -> Result<(Vec<(f64, String)>, Option<i32>)> {
    let (l, c, _) = finish_t(k, timeout_s)?;
    Ok((l, c))
}

/// As `finish`, and whether the harness had to kill the child on timeout.
pub fn finish_t(mut k: Kid, timeout_s: f64) -> Result<(Vec<(f64, String)>, Option<i32>, bool)> {
    drop(k.stdin.take());
    let until = Instant::now() + Duration::from_secs_f64(timeout_s);
    let mut timed_out = false;
    loop {
        match k.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(l) => k.lines.push(l),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {
                timed_out = true;
                let _ = k.child.kill();
                break;
            }
        }
    }
    let st = k.child.wait()?;
    Ok((k.lines, st.code(), timed_out))
}

pub fn kill9(pid: u32) {
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
}

fn result_of(lines: &[(f64, String)], prefix: &str) -> Option<(f64, Value)> {
    lines.iter().rev().find_map(|(t, l)| l.strip_prefix(prefix).and_then(|r| serde_json::from_str(r.trim()).ok().map(|v| (*t, v))))
}

/// The second-process reader's result. It fails unless it produced a RESULT, exited cleanly,
/// had no errors, overlapped each window, and its sampled graph answers (Q1 paths, Q6
/// neighbourhood: snapshot-only results) equal the reference.
pub fn collect_reader(k: Kid, idle: Option<(f64, f64)>, w: (f64, f64), o: &mut Oracle, ds: &Dataset) -> Result<(Value, bool)> {
    let (lines, code) = finish(k, 120.0)?;
    let Some((_, v)) = result_of(&lines, "RESULT") else { return Ok((json!({"error": "no RESULT line", "exit": code}), true)) };
    let trace: Vec<(String, f64, f64)> = serde_json::from_value(v["trace"].clone()).unwrap_or_default();
    let within = |a: f64, b: f64| -> Vec<f64> { trace.iter().filter(|t| t.1 >= a && t.1 <= b).map(|t| t.2).collect() };
    let during = within(w.0, w.1);
    let idle_s = idle.map(|(a, b)| within(a, b));
    // separate budgets: up to 60 write-window answers and 20 idle answers, evenly spaced
    let all: Vec<Value> = v["samples"].as_array().cloned().unwrap_or_default();
    let write_s = budget(&all, w, 60, false);
    let idle_samples = idle.map(|iw| budget(&all, iw, 20, false)).unwrap_or_default();
    let mut verify = |xs: &[Value]| -> Result<(usize, usize)> {
        let (mut checked, mut wrong) = (0, 0);
        for s in xs {
            let arg = s["arg"].as_i64().unwrap_or(0);
            let op = match s["kind"].as_str() {
                Some("q1_paths_6") => Op::Q1Paths(arg, 6),
                Some("q6_neighbourhood") => Op::Q6N(arg),
                _ => continue,
            };
            let snap: Vec<Id> = serde_json::from_value(s["snap"].clone()).unwrap_or_default();
            checked += 1;
            if Some(o.digest(&op, &snap, ds)?) != digest_of(&s["digest"]) {
                wrong += 1;
            }
        }
        Ok((checked, wrong))
    };
    let (wc, ww) = verify(&write_s)?;
    let (ic, iw) = verify(&idle_samples)?;
    let errors = v["errors"].as_array().map(|a| a.len()).unwrap_or(1);
    let failed = code != Some(0) || errors > 0 || during.is_empty() || idle_s.as_ref().is_some_and(|x| x.is_empty()) || ww + iw > 0 || wc < super::run::MIN_VERIFIED || (idle.is_some() && ic == 0);
    Ok((json!({"process_class": "second process, SQL (step), configured manifest", "idle": idle_s.map(|x| stats_raw(&x)), "during_writes": stats_raw(&during), "errors": v["errors"], "settings": v["settings"],
        "write_window_checked": wc, "write_window_wrong": ww, "idle_checked": ic, "idle_wrong": iw, "min_write_window_verified": super::run::MIN_VERIFIED, "exit": code, "failed": failed}), failed))
}

/// Up to `n` evenly spaced samples started inside window `w`, taken from the kinds that can be
/// verified (Q1 paths, Q6 neighbourhood), filtered **before** the budget so a Q3-heavy window
/// cannot starve verification. `legacy` filters after (the R1c defect; self-test only).
pub fn budget(all: &[Value], w: (f64, f64), n: usize, legacy: bool) -> Vec<Value> {
    let eligible = |s: &Value| matches!(s["kind"].as_str(), Some("q1_paths_6") | Some("q6_neighbourhood"));
    let in_win = |s: &Value| s["start_ms"].as_f64().is_some_and(|t| t >= w.0 && t <= w.1);
    let xs: Vec<Value> = all.iter().filter(|s| in_win(s) && (legacy || eligible(s))).cloned().collect();
    let picked: Vec<Value> = if xs.len() <= n { xs } else { (0..n).map(|i| xs[i * xs.len() / n].clone()).collect() };
    picked.into_iter().filter(eligible).collect()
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
    for k in kids.iter_mut() {
        wait_line(k, "READY", 300.0)?;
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
        round.results.push(r);
    }
    Ok(round)
}

/// Server-start actions reported by a round's processes: (started, reused).
fn start_actions(rs: &[Value]) -> (usize, usize) {
    let a = |w: &str| rs.iter().filter(|r| r["open"]["start"]["action"].as_str().is_some_and(|x| x.starts_with(w))).count();
    (a("started"), a("reused"))
}

#[allow(clippy::too_many_arguments)]
pub fn cli(cand: Cand, size: &str, seed: u64, out: &Path, rounds: usize, ns: &[usize], rep: usize) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    let tmp = out_dir(out, "tmp")?;
    let small = tmp.join(format!("cli-small-{size}.json"));
    let stress = tmp.join(format!("cli-stress-{size}.json"));
    let pair = tmp.join(format!("cli-pair-{size}.json"));
    write_payload(&small, &ds.cli_small)?;
    write_payload(&stress, &ds.cli_stress)?;
    write_payload(&pair, &ds.cli_main_pair)?;
    let fx = fixture_name(cand, size);
    let store = format!("cli-{}-{size}", cand.short());
    let cluster = if cand == Cand::Pg { Some(Cluster::new(&store, &pg_bin()?)) } else { None };
    let base = base_params(&ds);
    let (ent, req) = (ds.params.entities[0], ds.params.requirements[0]);
    let mut next = 0usize;
    let mut blocks = vec![];
    let mut failures: Vec<String> = vec![];
    let head_of = |c: &CommitWrite| -> Vec<Id> {
        let mut h = ds.snap_hist.clone();
        h[0] = c.commit.id;
        h
    };
    let mut class_check = |phase: &str, rs: &[Value], stopped: bool, failures: &mut Vec<String>| {
        if cand != Cand::Pg {
            return;
        }
        let (st, _) = start_actions(rs);
        let want = if stopped { 1 } else { 0 };
        if st != want {
            failures.push(format!("{phase}: {st} processes started the server, expected {want}"));
        }
    };
    for &n in ns {
        clone_fixture(cand, &fx, &store)?;
        o.reset_to_fixture(&ds);
        for round in 0..rounds {
            let stopped = cand == Cand::Pg && round == 0;
            let state = if stopped { "first invocation after server stop" } else if cand == Cand::Pg { "server retained after exit" } else { "no server" };
            let idxs: Vec<usize> = (next..next + n).collect();
            next += n;
            let cs: Vec<&CommitWrite> = idxs.iter().map(|i| &ds.cli_small[*i]).collect();
            // write phase
            if let (true, Some(c)) = (stopped, &cluster) {
                c.stop()?;
            }
            let ps: Vec<PathBuf> = (0..n)
                .map(|i| {
                    let p = tmp.join(format!("cli-params-{n}-{round}-{i}.json"));
                    let mut v = base.clone();
                    v["expected_old"] = Value::Null;
                    write_json(&p, &v).map(|_| p)
                })
                .collect::<Result<_>>()?;
            let w = cli_round(cand, &store, n, true, &small, &idxs, &ps)?;
            failures.extend(w.failures.iter().cloned());
            class_check(&format!("n={n} round {round} write"), &w.results, stopped, &mut failures);
            let mut written: Vec<usize> = vec![];
            for (i, r) in w.results.iter().enumerate() {
                if !r["error"].is_null() || r["exit"] != json!(0) {
                    continue;
                }
                // the oracle's own head, never the child's report
                let head = head_of(cs[i]);
                if r["committed"] != json!(true) || r["snap"] != json!(head) {
                    failures.push(format!("writer {i}: not committed or reported head {} differs from {head:?}", r["snap"]));
                    continue;
                }
                o.wrote(cs[i]);
                written.push(i);
                if digest_of(&r["q6"]) != Some(o.digest(&Op::Q6N(ent), &head, &ds)?) {
                    failures.push(format!("writer {i}: q6 mismatch at {head:?}"));
                }
            }
            // query-only phase at the heads the oracle wrote, same server class
            if let (true, Some(c)) = (stopped, &cluster) {
                c.stop()?;
            }
            let qs: Vec<PathBuf> = written
                .iter()
                .map(|i| {
                    let p = tmp.join(format!("cli-qparams-{n}-{round}-{i}.json"));
                    let mut v = base.clone();
                    v["snap"] = json!(head_of(cs[*i]));
                    write_json(&p, &v).map(|_| p)
                })
                .collect::<Result<_>>()?;
            let q = cli_round(cand, &store, qs.len(), false, &small, &idxs, &qs)?;
            failures.extend(q.failures.iter().cloned());
            class_check(&format!("n={n} round {round} query"), &q.results, stopped, &mut failures);
            for (j, r) in q.results.iter().enumerate() {
                if !r["error"].is_null() || r["exit"] != json!(0) {
                    continue;
                }
                let head = head_of(cs[written[j]]);
                if r["snap"] != json!(head) || digest_of(&r["q3"]) != Some(o.digest(&Op::Q3(req), &head, &ds)?) || digest_of(&r["q6"]) != Some(o.digest(&Op::Q6N(ent), &head, &ds)?) {
                    failures.push(format!("query {j}: mismatch at {head:?}"));
                }
            }
            blocks.push(json!({"n": n, "round": round, "write": {"server": state, "results": w.results}, "query": {"server": state, "results": q.results}}));
        }
        // every commit of the block wholly present by content, every branch ref at its commit
        with_rec!(cand, &store, false, |rec, _open| {
            let mut rec = rec;
            for i in (next - rounds * n)..next {
                let c = &ds.cli_small[i];
                let (st, d) = super::rows::commit_state(&mut rec, c)?;
                if st != "whole" || rec.ref_get(c.commit.repo_id, &c.ref_name)? != Some(c.commit.id) {
                    failures.push(format!("commit {}: {st} {d} or ref not moved", c.commit.id));
                }
            }
        });
        remove_store(cand, &store)?;
    }
    // same-ref conflict: two processes advance `main` from the same parent
    clone_fixture(cand, &fx, &store)?;
    o.reset_to_fixture(&ds);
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
            let (ws, _) = super::rows::commit_state(&mut rec, &ds.cli_main_pair[w])?;
            let (ls, _) = super::rows::commit_state(&mut rec, &ds.cli_main_pair[1 - w])?;
            ok = head == Some(ds.cli_main_pair[w].commit.id) && ws == "whole" && ls == "absent";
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
    o.reset_to_fixture(&ds);
    let bp = tmp.join("cli-observer.json");
    write_json(&bp, &base)?;
    let mut ob = spawn_child(&["observer", "--cand", cand.short(), "--sync", cand.sync_arg(), "--store", &store, "--params", &bp.display().to_string()])?;
    wait_line(&mut ob, "READY", 300.0)?;
    let wp = tmp.join("cli-observer-writer.json");
    let mut v = base.clone();
    v["expected_old"] = json!(ds.snap_hist[0]);
    write_json(&wp, &v)?;
    let wr = cli_round(cand, &store, 1, true, &pair, &[0], &[wp])?;
    o.wrote(&ds.cli_main_pair[0]);
    send(&mut ob, "COMMITTED")?;
    let (lines, code) = finish(ob, 120.0)?;
    let obs = result_of(&lines, "RESULT").map(|x| x.1).unwrap_or_else(|| json!({"error": "no RESULT", "exit": code}));
    let snap = head_of(&ds.cli_main_pair[0]);
    let ok = obs["snap"] == json!(snap)
        && digest_of(&obs["q1"]) == Some(o.digest(&Op::Q1Paths(ds.params.categories[0], 6), &snap, &ds)?)
        && digest_of(&obs["q6"]) == Some(o.digest(&Op::Q6N(ent), &snap, &ds)?)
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
        "candidate": cand.label(), "size": size, "run": rep, "rounds": rounds, "ns": ns, "blocks": blocks,
        "conflict": conflict, "observer": observer,
        "stress_1pct": {"results": st.results, "failures": st.failures},
        "failures": failures, "g2_pass": failures.is_empty(), "env": env_meta(),
    });
    write_json(&out.join("cli").join(format!("{size}-{}-{}-run{rep}.json", cand.short(), cand.sync_arg())), &res)?;
    Ok(res)
}

// ---------------------------------------------------------------- P8 crash

/// The child exited by SIGKILL within `secs` (it is reaped here, so a zombie does not count as
/// alive).
fn child_killed(k: &mut Kid, secs: f64) -> bool {
    use std::os::unix::process::ExitStatusExt;
    let until = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < until {
        if let Ok(Some(st)) = k.child.try_wait() {
            return st.signal() == Some(9);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn wait_gone(pid: u32, secs: f64) -> bool {
    let until = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < until {
        if !lifecycle::pid_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Run one crash trial and check the store against the journal of submitted writes.
#[allow(clippy::too_many_arguments)]
fn crash_trial(cand: Cand, ds: &Dataset, o: &mut Oracle, fx: &str, store: &str, payload: &Path, variant: &str, point: &str, delay_ms: u64, ack_before: bool) -> Result<Value> {
    crash_trial_x(cand, ds, o, fx, store, payload, variant, point, delay_ms, ack_before, false, false)
}

/// `orphan`: self-test only, insert one status-history row keyed by a claim of the last
/// (never submitted) chain commit before the oracle runs.
#[allow(clippy::too_many_arguments)]
fn crash_trial_x(cand: Cand, ds: &Dataset, o: &mut Oracle, fx: &str, store: &str, payload: &Path, variant: &str, point: &str, delay_ms: u64, ack_before: bool, orphan: bool, legacy_absence: bool) -> Result<Value> {
    clone_fixture(cand, fx, store)?;
    o.reset_to_fixture(ds);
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
            // the registered window: uniformly 0-1.5 s after the first acknowledgement
            wait_line(&mut k, "ACK", 120.0)?;
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
    }
    let pm = if cand == Cand::Pg { Cluster::new(store, &pg_bin()?).postmaster_pid() } else { None };
    let child_pid = k.child.id();
    let mut signals = serde_json::Map::new();
    match variant {
        "kill_writer" => {
            kill9(child_pid);
            signals.insert("writer_killed".into(), json!(child_killed(&mut k, 5.0)));
        }
        "kill_postmaster" => {
            // the writer is not killed: it must notice the dead server on its own
            let p = pm.context("no postmaster")?;
            kill9(p);
            signals.insert("postmaster_gone".into(), json!(wait_gone(p, 5.0)));
            if point != "random" {
                let _ = send(&mut k, "RESUME");
            }
        }
        "kill_both" => {
            let p = pm.context("no postmaster")?;
            kill9(p);
            kill9(child_pid);
            signals.insert("postmaster_gone".into(), json!(wait_gone(p, 5.0)));
            signals.insert("writer_killed".into(), json!(child_killed(&mut k, 5.0)));
        }
        _ => bail!("unknown variant"),
    }
    let (lines, code, hung) = finish_t(k, 60.0)?;
    let delivered = signals.values().all(|v| v == &json!(true));
    let submitted: Vec<Id> = lines.iter().filter_map(|(_, l)| l.strip_prefix("SUBMIT ").and_then(|x| x.trim().parse().ok())).collect();
    let acked: Vec<Id> = lines.iter().filter_map(|(_, l)| l.strip_prefix("ACK ").and_then(|x| x.trim().parse().ok())).collect();
    if orphan {
        let last = ds.crash_chain.last().unwrap();
        let claim = last.claims.first().context("no claim")?.id;
        with_rec!(cand, store, false, |rec, _open| {
            let mut rec = rec;
            rec.exec_raw(&format!("INSERT INTO claim_status_history VALUES ({claim}, 1, 'inferred', 'retracted', 'orphan')"))?;
        });
    }
    // recovery: a fresh process opens the store and answers Q3 (timed to its answer)
    let bp = out_dir(&root().join("results-e3"), "tmp")?.join(format!("crash-params-{store}.json"));
    write_json(&bp, &base_params(ds))?;
    let rec_run = cold_once(cand, store, "q3", &bp, &[]);
    let recovery_s = rec_run.as_ref().ok().and_then(|v| v["spawn_to_answer_s"].as_f64());
    // the oracle
    let mut problems: Vec<String> = vec![];
    let mut states: Vec<Value> = vec![];
    let mut last_whole: Option<Id> = None;
    let mut integrity = json!(null);
    let mut projection = json!(null);
    with_rec!(cand, store, false, |rec, _open| {
        let mut p = ProjectedStore::new(rec, "petgraph", "crash-check");
        let mut seen_absent = false;
        for (i, c) in chain.iter().enumerate() {
            let id = c.commit.id;
            let (sub, ack) = (submitted.contains(&id), acked.contains(&id));
            // a commit never submitted must be absent (one presence query); a submitted one is
            // compared by content, every table
            // every table is checked for every commit, keyed by the commit id and by the commit's
            // own claims, so an orphan row (status history, link, association...) is found even for
            // a commit never submitted. `legacy_absence` is the R1c defect (self-test only).
            let (st, detail) = if !sub && legacy_absence {
                let pr = p.rec().presence(c)?;
                (if pr.absent() { "absent".to_string() } else { "present_unsubmitted".to_string() }, json!(pr))
            } else {
                let (st, d) = super::rows::commit_state(p.rec(), c)?;
                if !sub && st != "absent" {
                    ("present_unsubmitted".to_string(), d)
                } else {
                    (st, d)
                }
            };
            match st.as_str() {
                "whole" => {
                    if seen_absent {
                        problems.push(format!("commit {i} whole after an absent one"));
                    }
                    if !sub {
                        problems.push(format!("commit {i} present but never submitted"));
                    }
                    let got: HashSet<Id> = p.rec().snapshot_uvs(&[id])?.into_iter().collect();
                    let want: HashSet<Id> = o.r.manifest_of(id).iter().cloned().collect();
                    if got != want {
                        problems.push(format!("commit {i}: resolved manifest differs"));
                    }
                    o.wrote(c);
                    last_whole = Some(id);
                }
                "absent" => {
                    seen_absent = true;
                    if ack {
                        problems.push(format!("acknowledged commit {i} ({id}) lost"));
                    }
                }
                "present_unsubmitted" => problems.push(format!("commit {i} present but never submitted: {detail}")),
                _ => problems.push(format!("commit {i} partial: {detail}")),
            }
            if sub || st != "absent" {
                states.push(json!({"i": i, "id": id, "submitted": sub, "acked": ack, "state": st}));
            }
        }
        let head = p.rec().ref_get(ds.params.repos[0], "main")?;
        let want = last_whole.or(Some(ds.snap_hist[0]));
        if head != want {
            problems.push(format!("main ref {head:?}, journal says {want:?}"));
        }
        // the post-recovery projection check at the journal's head
        let mut snap = ds.snap_hist.clone();
        snap[0] = want.unwrap();
        p.serve_refs(&snap, &vec!["main".to_string(); snap.len()])?;
        let chk = p.check_against(&snap)?;
        let q1 = p.q1_paths(ds.params.categories[0], 6, &snap)?.digest();
        let q1_ok = Some(q1) == o.digest(&Op::Q1Paths(ds.params.categories[0], 6), &snap, ds).ok();
        let leaks = p.q5_any_leak(&snap)?;
        let q5_ok = o.invalid_witnesses(&leaks, &snap) == 0 && Some(leaks.digest()) == o.digest(&Op::Q5, &snap, ds).ok();
        if chk["ok"] != json!(true) || !q1_ok || !q5_ok {
            problems.push("post-recovery projection check failed".into());
        }
        projection = json!({"rebuild_check": chk, "q1_ok": q1_ok, "q5_ok": q5_ok});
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
        let _ = p.shutdown();
    });
    let integrity_ok = integrity == json!("ok") || integrity["pg_amcheck_exit"] == json!(0);
    if !integrity_ok {
        problems.push("integrity check failed".into());
    }
    if rec_run.is_err() {
        problems.push(format!("recovery failed: {:?}", rec_run.as_ref().err()));
    }
    remove_store(cand, store)?;
    // a trial is valid if the signals were delivered and the kill landed inside the burst
    // a writer the harness had to kill on timeout after a postmaster-only kill hung: a failure
    if hung && variant == "kill_postmaster" {
        problems.push("the writer hung after the server died; the harness killed it on timeout".into());
    }
    let valid = delivered && acked.len() < chain.len();
    Ok(json!({"variant": variant, "kill_point": point, "delay_ms": delay_ms, "valid": valid, "signals": signals, "writer_exit": code,
        "writer_hung": hung, "ok_by_construction_note": "a kill after the chain ends is invalid", "submitted": submitted.len(), "acked": acked.len(), "states": states, "last_whole": last_whole, "recovery_s": recovery_s,
        "projection": projection, "integrity": integrity, "problems": problems, "ok": problems.is_empty()}))
}

pub fn crash(cand: Cand, size: &str, seed: u64, out: &Path, random_trials: usize, rep: usize) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    let tmp = out_dir(out, "tmp")?;
    let payload = tmp.join(format!("crash-chain-{size}.json"));
    write_payload(&payload, &ds.crash_chain)?;
    let fx = fixture_name(cand, size);
    let store = format!("crash-{}-{size}", cand.short());
    let variants: &[&str] = if cand == Cand::Pg { &["kill_writer", "kill_postmaster", "kill_both"] } else { &["kill_writer"] };
    let mut rng = Rng::new(seed ^ 0xC4A5 ^ rep as u64);
    let mut trials = vec![];
    // calibration: the commit rate at this size; the chain must cover the 1.5 s random window at
    // least twice over, else every random trial would risk landing after it ends (S3)
    let cal = crash_trial(cand, &ds, &mut o, &fx, &store, &payload, "kill_writer", "random", 1500, false)?;
    let acked_in_window = cal["acked"].as_u64().unwrap_or(0) as f64;
    let margin = ds.crash_chain.len() as f64 / acked_in_window.max(1.0);
    let chain_ok = margin >= 2.0;
    for v in variants {
        for point in ["in_tx", "after_commit_before_ack"] {
            trials.push(crash_trial(cand, &ds, &mut o, &fx, &store, &payload, v, point, 0, false)?);
        }
        for _ in 0..random_trials {
            let d = rng.range(0, 1500) as u64;
            trials.push(crash_trial(cand, &ds, &mut o, &fx, &store, &payload, v, "random", d, false)?);
        }
    }
    let failures: Vec<String> = trials.iter().filter(|t| t["ok"] != json!(true)).map(|t| format!("{} {} {}: {}", t["variant"], t["kill_point"], t["delay_ms"], t["problems"])).collect();
    let mut invalid = trials.iter().filter(|t| t["valid"] != json!(true)).count();
    if !chain_ok {
        invalid += 1;
    }
    let rec: Vec<f64> = trials.iter().filter_map(|t| t["recovery_s"].as_f64()).collect();
    let res = json!({"candidate": cand.label(), "size": size, "run": rep, "calibration": {"acked_in_1_5_s": acked_in_window, "chain": ds.crash_chain.len(), "margin": margin, "ok": chain_ok, "trial": cal}, "trials": trials, "recovery": stats_raw(&rec), "failures": failures, "invalid_trials": invalid,
        "g3_pass": failures.is_empty() && invalid == 0, "env": env_meta(),
        "claim": "process crashes only; no failure observed in these trials is not a guarantee"});
    write_json(&out.join("crash").join(format!("{size}-{}-{}-run{rep}.json", cand.short(), cand.sync_arg())), &res)?;
    Ok(res)
}

/// One crash trial for the self-test (negative control of the oracle).
pub fn crash_one(cand: Cand, size: &str, seed: u64, out: &Path, point: &str, ack_before: bool) -> Result<Value> {
    crash_one_x(cand, size, seed, out, point, ack_before, false, false)
}

#[allow(clippy::too_many_arguments)]
pub fn crash_one_x(cand: Cand, size: &str, seed: u64, out: &Path, point: &str, ack_before: bool, orphan: bool, legacy_absence: bool) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    let tmp = out_dir(out, "tmp")?;
    let payload = tmp.join(format!("crash-chain-{size}.json"));
    write_payload(&payload, &ds.crash_chain)?;
    crash_trial_x(cand, &ds, &mut o, &fixture_name(cand, size), &format!("crashst-{}", cand.short()), &payload, "kill_writer", point, 0, ack_before, orphan, legacy_absence)
}

// ---------------------------------------------------------------- P9 cold start

/// One fresh process: spawn to the child's own answer time (results are hashed after it).
pub fn cold_once(cand: Cand, store: &str, mode: &str, params: &Path, env: &[(&str, String)]) -> Result<Value> {
    let mut k = spawn_child_env(&["cold", "--cand", cand.short(), "--sync", cand.sync_arg(), "--store", store, "--mode", mode, "--params", &params.display().to_string()], env)?;
    let spawned = k.spawned_ms;
    let (_, rest) = wait_line(&mut k, "ANSWER", 300.0)?;
    let _ = finish(k, 30.0);
    let mut v: Value = serde_json::from_str(&rest)?;
    let ta = v["t_answer_ms"].as_f64().unwrap_or(f64::NAN);
    v["spawn_to_answer_s"] = json!((ta - spawned) / 1e3);
    v["open_to_answer_s"] = json!((ta - v["t_open_ms"].as_f64().unwrap_or(f64::NAN)) / 1e3);
    Ok(v)
}

pub fn cold(cand: Cand, size: &str, seed: u64, out: &Path, reps: usize, rep: usize) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let mut o = Oracle::new(&ds);
    o.reset_to_fixture(&ds);
    let tmp = out_dir(out, "tmp")?;
    let bp = tmp.join(format!("cold-params-{size}.json"));
    write_json(&bp, &base_params(&ds))?;
    let store = format!("cold-{}-{size}", cand.short());
    clone_fixture(cand, &fixture_name(cand, size), &store)?;
    let cluster = if cand == Cand::Pg { Some(Cluster::new(&store, &pg_bin()?)) } else { None };
    let mut cells = serde_json::Map::new();
    let states: &[&str] = if cand == Cand::Pg { &["server_stopped", "server_running"] } else { &["no_server"] };
    for state in states {
        for mode in ["q3", "q1"] {
            let mut runs = vec![];
            let (mut wrong, mut class_errors) = (0, 0);
            for _ in 0..reps {
                if let Some(c) = &cluster {
                    if *state == "server_stopped" {
                        c.stop()?;
                    } else {
                        c.ensure_running()?;
                    }
                }
                let v = cold_once(cand, &store, mode, &bp, &[])?;
                if cluster.is_some() {
                    let a = v["open"]["start"]["action"].as_str().unwrap_or("");
                    if (*state == "server_stopped") != a.starts_with("started") {
                        class_errors += 1;
                    }
                }
                let snap: Vec<Id> = serde_json::from_value(v["snap"].clone()).unwrap_or_default();
                let op = if mode == "q1" { Op::Q1Paths(ds.params.categories[0], 6) } else { Op::Q3(ds.params.requirements[0]) };
                if digest_of(&v["digest"]) != Some(o.digest(&op, &snap, &ds)?) {
                    wrong += 1;
                }
                runs.push(v);
            }
            let t: Vec<f64> = runs.iter().filter_map(|r| r["spawn_to_answer_s"].as_f64()).collect();
            let over = t.iter().filter(|x| **x > CALL_LIMIT_S).count();
            let mut st = stats_raw(&t);
            st["over_120_s"] = json!(over);
            st["wrong_answers"] = json!(wrong);
            st["server_class_errors"] = json!(class_errors);
            // failures are per cell: a slow call in an information-only cell fails only that cell
            st["failed"] = json!(over > 0 || t.len() != reps || wrong > 0 || class_errors > 0);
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
    let res = json!({"candidate": cand.label(), "size": size, "run": rep, "reps": reps, "idle_server": idle,
        "ok": cold_ok(&cells, false), "cells": cells, "env": env_meta(),
        "quantile_rule": "nearest rank; with 20 runs p95 is the 19th value"});
    write_json(&out.join("coldstart").join(format!("{size}-{}-{}-run{rep}.json", cand.short(), cand.sync_arg())), &res)?;
    Ok(res)
}

/// P9's gate: every *gated* cell (Q1 with the server stopped, or SQLite's no-server Q1) must
/// pass. Information-only cells carry their own `failed` and never fail the action. `legacy`
/// is the R1c defect (any failed cell fails the action; self-test only).
pub fn cold_ok(cells: &serde_json::Map<String, Value>, legacy: bool) -> bool {
    cells.values().filter(|c| legacy || c["gated"] == json!(true)).all(|c| c["failed"] == json!(false)) && cells.values().any(|c| c["gated"] == json!(true))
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

fn sh(cmd: &str, args: &[&str]) -> Value {
    match Command::new(cmd).args(args).output() {
        Ok(o) => json!({"exit": o.status.code(), "stdout": String::from_utf8_lossy(&o.stdout), "stderr": String::from_utf8_lossy(&o.stderr)}),
        Err(e) => json!({"error": e.to_string()}),
    }
}

const PG_RELEASE: &str = "17.12.0";
const PG_ASSET: &str = "postgresql-17.12.0-aarch64-apple-darwin.tar.gz";

/// P10. PostgreSQL: download the pinned archive into an empty directory, check its SHA-256
/// against the bytes received and the release's published checksum, extract, then initialise,
/// start and query through the candidate's own lifecycle (socket only, peer). SQLite: a fresh
/// store created and queried by the CLI itself, and the release-binary size of the `sqlite`
/// feature measured with a minimal crate built with and without it.
pub fn install(cand: Cand, out: &Path, runs: usize, rep: usize) -> Result<Value> {
    let mut rs = vec![];
    let mut extra = json!({});
    match cand {
        Cand::Pg => {
            let base_url = format!("https://github.com/theseus-rs/postgresql-binaries/releases/download/{PG_RELEASE}");
            for i in 0..runs {
                let dir = lifecycle::app_dir().join(format!("install-{i}"));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir)?;
                let arch = dir.join(PG_ASSET);
                let t = Instant::now();
                let dl = Command::new("curl").args(["-sSfL", "-o"]).arg(&arch).arg(format!("{base_url}/{PG_ASSET}")).status()?;
                let download_s = t.elapsed().as_secs_f64();
                let bytes = std::fs::metadata(&arch).map(|m| m.len()).unwrap_or(0);
                let got = sh("shasum", &["-a", "256", &arch.display().to_string()])["stdout"].as_str().unwrap_or("").split_whitespace().next().unwrap_or("").to_string();
                let published = Command::new("curl").args(["-sSfL", &format!("{base_url}/{PG_ASSET}.sha256")]).output().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_string()).unwrap_or_default();
                let inst = dir.join("inst");
                std::fs::create_dir_all(&inst)?;
                let tar = Command::new("tar").arg("-xzf").arg(&arch).arg("-C").arg(&inst).status()?;
                let bin = std::fs::read_dir(&inst)?.flatten().map(|e| e.path().join("bin")).find(|b| b.join("postgres").exists());
                let mut first = json!(null);
                let mut first_run_s = f64::NAN;
                if let Some(b) = &bin {
                    let c = Cluster::new(&format!("install-c{i}"), b);
                    c.destroy()?;
                    let r = c.init().and_then(|_| {
                        let mut cl = c.connect()?;
                        cl.query_one("SELECT 1", &[])?;
                        Ok(())
                    });
                    // the timer stops at the first answered query, before any cleanup
                    first_run_s = t.elapsed().as_secs_f64();
                    first = json!({"ok": r.is_ok(), "error": r.err().map(|e| format!("{e:#}"))});
                    let _ = c.destroy();
                }
                if i == 0 {
                    if let Some(b) = &bin {
                        let p = b.join("postgres").display().to_string();
                        extra["signing"] = json!({"binary": p, "xattr": sh("xattr", &["-l", &p]), "codesign": sh("codesign", &["-dv", "--verbose=4", &p]), "spctl": sh("spctl", &["-a", "-vv", "-t", "exec", &p])});
                    }
                }
                rs.push(json!({"run": i, "download_ok": dl.success(), "download_s": download_s, "compressed_bytes": bytes, "sha256_received": got, "sha256_published": published,
                    "digest_matches": !got.is_empty() && got == published, "extract_ok": tar.success(), "extracted_bytes": crate::backends::dir_size(&inst), "first_query": first, "first_run_s": first_run_s,
                    "ok": dl.success() && tar.success() && first["ok"] == json!(true) && !got.is_empty() && got == published}));
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        Cand::Sqlite { sync_full } => {
            for i in 0..runs {
                let name = format!("install-s{i}");
                let _ = remove_store(cand, &name);
                let t = Instant::now();
                let r = open_sqlite(&name, sync_full, true).and_then(|mut s| {
                    s.exec_schema()?;
                    s.rows_text("SELECT count(*) FROM commits", None)
                });
                let first_run_s = t.elapsed().as_secs_f64();
                rs.push(json!({"run": i, "first_run_s": first_run_s, "ok": r.is_ok(), "error": r.err().map(|e| format!("{e:#}")), "download_bytes": 0}));
                let _ = remove_store(cand, &name);
            }
            // release-binary size increment of bundled SQLite: a minimal crate with and without it
            let m = root().join("e3-size");
            let target = root().join("target").join("e3-size");
            let build = |feat: bool| -> Result<u64> {
                let mut c = Command::new("cargo");
                c.args(["build", "--release", "--quiet", "--manifest-path"]).arg(m.join("Cargo.toml")).env("CARGO_TARGET_DIR", &target);
                if feat {
                    c.args(["--features", "sqlite"]);
                }
                if !c.status()?.success() {
                    bail!("e3-size build failed");
                }
                Ok(std::fs::metadata(target.join("release").join("e3-size"))?.len())
            };
            let without = build(false)?;
            let with = build(true)?;
            extra["binary_size"] = json!({"without_sqlite": without, "with_sqlite": with, "increment_bytes": with as i64 - without as i64, "crate": "prototypes/storage-bench/e3-size"});
        }
    }
    let ok = rs.iter().all(|r| r["ok"] == json!(true));
    let res = json!({"candidate": cand.label(), "run": rep, "runs": rs, "extra": extra, "ok": ok, "env": env_meta(),
        "note": "PostgreSQL first run = download + checksum + extract + initdb + start + first query through the candidate's lifecycle, as a normal user"});
    write_json(&out.join("install").join(format!("{}-run{rep}.json", cand.short())), &res)?;
    Ok(res)
}
