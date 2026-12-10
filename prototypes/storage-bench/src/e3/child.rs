//! E3 child processes (`storage-bench e3-child <kind>`). Each prints `READY ...` when it waits
//! for the parent, reads `GO` (or another word) on stdin, and prints one `RESULT {json}` line.
//! Stdout is line-buffered by hand (explicit flush) so the parent sees each line at once.

use super::*;
use crate::with_rec;
use crate::harness::Op;
use std::io::{BufRead, Write};

fn say(s: &str) {
    println!("{s}");
    let _ = std::io::stdout().flush();
}

fn wait_word(w: &str) -> Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if std::io::stdin().lock().read_line(&mut line)? == 0 {
            bail!("stdin closed while waiting for {w}");
        }
        if line.trim() == w {
            return Ok(());
        }
    }
}

fn params(path: &str) -> Result<Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

fn ids(v: &Value) -> Vec<Id> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// Write through the record store with the E3 retry rule (transient, pre-commit only).
fn rec_write<R: RecordStore>(r: &mut R, c: &CommitWrite, old: Option<Id>, retries: &mut u64) -> Result<bool> {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match r.w2_commit_ref(c, old) {
            Ok(b) => return Ok(b),
            Err(e) => {
                match r.presence(c) {
                    Ok(p) if p.commit_row > 0 => return Err(e.context("failure after commit (not retried)")),
                    Ok(_) => {}
                    Err(le) => return Err(e.context(format!("uncertain: presence lookup failed ({le:#}); not retried"))),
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

pub fn main(kind: &str, a: &BTreeMap<String, String>) -> Result<()> {
    let t_main = epoch_ms();
    let get = |k: &str| a.get(k).cloned().unwrap_or_default();
    let cand = Cand::parse(&get("cand"), &get("sync"))?;
    let store = get("store");
    match kind {
        "cli-op" => cli_op(cand, &store, a, t_main),
        "reader" => reader(cand, &store, a),
        "crash-writer" => crash_writer(cand, &store, a),
        "cold" => cold(cand, &store, a, t_main),
        "observer" => observer(cand, &store, a),
        "pg-start" => pg_start(&store, a),
        "memtest" => {
            let v = super::selftest::memtest(&get("size"), 42)?;
            say(&format!("RESULT {v}"));
            Ok(())
        }
        other => bail!("unknown e3-child {other}"),
    }
}

/// One CLI invocation: open the store, optionally commit one change with a ref
/// compare-and-swap, answer Q3 and Q6 neighbourhood (SQL, `step`; a fresh CLI process builds no
/// projection), exit.
fn cli_op(cand: Cand, store: &str, a: &BTreeMap<String, String>, t_main: f64) -> Result<()> {
    let pr = params(&a["params"])?;
    let write = a.get("mode").map(|m| m == "write").unwrap_or(false);
    let c = if write {
        let idx: usize = a["idx"].parse()?;
        Some(read_payload(Path::new(&a["payload"]))?.swap_remove(idx))
    } else {
        None
    };
    let t_ready = epoch_ms();
    say(&format!("READY {}", json!({"t_main_ms": t_main, "t_ready_ms": t_ready})));
    wait_word("GO")?;
    let t_go = epoch_ms();
    let mut out = json!({"t_main_ms": t_main, "t_ready_ms": t_ready, "t_go_ms": t_go});
    let r: Result<()> = (|| {
        with_rec!(cand, store, false, |rec, open| {
            let mut rec = rec;
            rec.set_graph_variant("step");
            out["open"] = open;
            out["t_open_ms"] = json!(epoch_ms());
            let mut snap = ids(&pr["snap"]);
            if let Some(c) = &c {
                let old: Option<Id> = pr["expected_old"].as_i64();
                let mut retries = 0;
                let ok = rec_write(&mut rec, c, old, &mut retries)?;
                out["committed"] = json!(ok);
                out["commit"] = json!(c.commit.id);
                out["retries"] = json!(retries);
                if ok {
                    snap[0] = c.commit.id;
                }
            }
            out["t_write_ms"] = json!(epoch_ms());
            out["snap"] = json!(snap);
            // a write invocation answers Q6 neighbourhood (depends on its snapshot only); a
            // query-only invocation answers Q3 and Q6. Results are hashed after the timer.
            let q3 = if c.is_none() { Some(rec.q3_requirement(pr["requirement"].as_i64().unwrap(), &snap)?) } else { None };
            let q6 = rec.q6_neighbourhood(pr["entity"].as_i64().unwrap(), &snap)?;
            out["t_answer_ms"] = json!(epoch_ms());
            out["q3"] = json!(q3.map(|x| x.digest()));
            out["q6"] = json!(q6.digest());
            out["settings"] = json!(rec.effective_settings()?);
            Ok(())
        })
    })();
    if let Err(e) = r {
        out["error"] = json!(format!("{e:#}"));
        say(&format!("RESULT {out}"));
        std::process::exit(2);
    }
    say(&format!("RESULT {out}"));
    Ok(())
}

/// The D2 second-process reader: SQL (`step`), the configured manifest unless `--manifest flat`
/// (the original defect, for the negative control), latest `main` head from the refs table.
fn reader(cand: Cand, store: &str, a: &BTreeMap<String, String>) -> Result<()> {
    let pr = params(&a["params"])?;
    let secs: f64 = a.get("secs").map(|s| s.parse().unwrap_or(10.0)).unwrap_or(10.0);
    let flat = a.get("manifest").map(|m| m == "flat").unwrap_or(false);
    let base = ids(&pr["snap"]);
    let repo = pr["repo"].as_i64().unwrap();
    let reqs = ids(&pr["requirements"]);
    let cats = ids(&pr["categories"]);
    let ents = ids(&pr["entities"]);
    macro_rules! body {
        ($r:expr) => {{
            let mut r = $r;
            r.set_graph_variant("step");
            let settings = r.effective_settings()?;
            say("READY");
            if a.get("nowait").is_none() {
                wait_word("GO")?;
            }
            let t0 = Instant::now();
            let mut trace: Vec<(String, f64, f64)> = vec![];
            let mut samples: Vec<Value> = vec![];
            let mut errors: Vec<String> = vec![];
            let mut i = 0usize;
            while t0.elapsed().as_secs_f64() < secs {
                let mut snap = base.clone();
                match r.ref_get(repo, "main") {
                    Ok(Some(h)) => snap[0] = h,
                    // a failed lookup is an error, never a reuse of the starting head
                    other => {
                        errors.push(format!("ref lookup failed: {other:?}"));
                        i += 1;
                        continue;
                    }
                }
                let (name, op) = match i % 3 {
                    0 => ("q3", Op::Q3(reqs[i % reqs.len()])),
                    1 => ("q1_paths_6", Op::Q1Paths(cats[i % cats.len()], 6)),
                    _ => ("q6_neighbourhood", Op::Q6N(ents[i % ents.len()])),
                };
                let start = epoch_ms();
                let t = Instant::now();
                let res: Result<Out> = match &op {
                    Op::Q3(q) => r.q3_requirement(*q, &snap).map(|x| Out::D(Box::new(x))),
                    Op::Q1Paths(c, h) => r.q1_paths(*c, *h, &snap).map(|x| Out::D(Box::new(x))),
                    Op::Q6N(e) => r.q6_neighbourhood(*e, &snap).map(|x| Out::D(Box::new(x))),
                    _ => unreachable!(),
                };
                let dt = t.elapsed().as_secs_f64();
                let res = res.map(|o| o.digest().unwrap());
                match res {
                    Ok(d) => {
                        trace.push((name.to_string(), start, dt));
                        // every answer is kept; the parent picks separate idle and write-window
                        // budgets and verifies the snapshot-only kinds (Q1 paths, Q6)
                        if samples.len() < 20_000 {
                            let (kind, arg) = match &op {
                                Op::Q3(x) => ("q3", *x),
                                Op::Q1Paths(x, _) => ("q1_paths_6", *x),
                                Op::Q6N(x) => ("q6_neighbourhood", *x),
                                _ => unreachable!(),
                            };
                            samples.push(json!({"kind": kind, "arg": arg, "start_ms": start, "snap": snap, "digest": d}));
                        }
                    }
                    Err(e) => errors.push(format!("{e:#}").chars().take(160).collect()),
                }
                i += 1;
                if a.get("once").is_some() {
                    break;
                }
            }
            say(&format!("RESULT {}", json!({"pid": std::process::id(), "settings": settings, "trace": trace, "samples": samples, "errors": errors, "manifest": if flat { "flat" } else { "configured" }})));
        }};
    }
    match cand {
        Cand::Sqlite { sync_full } => {
            let m = if flat { Manifest::Flat } else { Manifest::Delta };
            body!(crate::backends::sqlite::SqliteStore::open_e3(sqlite_path(store)?, m, store, sync_full)?)
        }
        Cand::Pg => {
            let (s, _) = open_pg(store, false)?;
            if flat {
                bail!("the flat-manifest control is SQLite-only (the original defect was in the SQLite reader)");
            }
            body!(s)
        }
    }
    Ok(())
}

/// Crash writer: commits the chain with ref compare-and-swap and acknowledges each commit on
/// stdout after it returns. `E3_PAUSE_BEFORE_COMMIT` (in the store) and `E3_PAUSE_AFTER_COMMIT`
/// give deterministic kill points; `E3_ACK_BEFORE_COMMIT=1` is the oracle's negative control.
fn crash_writer(cand: Cand, store: &str, a: &BTreeMap<String, String>) -> Result<()> {
    let chain = read_payload(Path::new(&a["payload"]))?;
    let mut old: Option<Id> = a.get("expected_old").and_then(|s| s.parse().ok());
    let pause_after: Option<Id> = std::env::var("E3_PAUSE_AFTER_COMMIT").ok().and_then(|v| v.parse().ok());
    let ack_before = std::env::var("E3_ACK_BEFORE_COMMIT").is_ok();
    with_rec!(cand, store, false, |rec, _open| {
        let mut rec = rec;
        say("READY");
        wait_word("GO")?;
        for c in &chain {
            // the journal: every write the child actually submits
            say(&format!("SUBMIT {}", c.commit.id));
            if ack_before {
                say(&format!("ACK {}", c.commit.id));
            }
            let mut retries = 0;
            if !rec_write(&mut rec, c, old, &mut retries)? {
                bail!("unexpected conflict at {}", c.commit.id);
            }
            if pause_after == Some(c.commit.id) {
                say(&format!("COMMITTED {}", c.commit.id));
                crate::backends::wait_resume();
            }
            if !ack_before {
                say(&format!("ACK {}", c.commit.id));
            }
            old = Some(c.commit.id);
        }
        say("DONE");
    });
    Ok(())
}

/// Cold start: open the store (PostgreSQL: start or reuse the server), then answer Q3 (SQL) or
/// Q1 paths at 6 hops (building the projection first). The parent times spawn to `ANSWER`.
fn cold(cand: Cand, store: &str, a: &BTreeMap<String, String>, t_main: f64) -> Result<()> {
    let pr = params(&a["params"])?;
    let q1 = a.get("mode").map(|m| m == "q1").unwrap_or(false);
    let repo = pr["repo"].as_i64().unwrap();
    let mut out = json!({"t_main_ms": t_main});
    with_rec!(cand, store, false, |rec, open| {
        let mut rec = rec;
        out["open"] = open;
        out["t_open_ms"] = json!(epoch_ms());
        let mut snap = ids(&pr["snap"]);
        if let Some(h) = rec.ref_get(repo, "main")? {
            snap[0] = h;
        }
        out["snap"] = json!(snap);
        if q1 {
            let mut p = ProjectedStore::new(rec, "petgraph", "cold");
            let t = Instant::now();
            p.serve_refs(&snap, &vec!["main".to_string(); snap.len()])?;
            out["build_s"] = json!(t.elapsed().as_secs_f64());
            let r = p.q1_paths(pr["category"].as_i64().unwrap(), 6, &snap)?;
            out["t_answer_ms"] = json!(epoch_ms());
            out["digest"] = json!(r.digest());
            out["hits"] = json!(p.counters().0);
            say(&format!("ANSWER {out}"));
        } else {
            rec.set_graph_variant("step");
            let r = rec.q3_requirement(pr["requirement"].as_i64().unwrap(), &snap)?;
            out["t_answer_ms"] = json!(epoch_ms());
            out["digest"] = json!(r.digest());
            say(&format!("ANSWER {out}"));
        }
    });
    Ok(())
}

/// An already-open reader with a projection: after another process commits on `main`, it
/// follows the ref and answers from the projection at the new head.
fn observer(cand: Cand, store: &str, a: &BTreeMap<String, String>) -> Result<()> {
    let pr = params(&a["params"])?;
    let repo = pr["repo"].as_i64().unwrap();
    with_rec!(cand, store, false, |rec, _open| {
        let mut snap = ids(&pr["snap"]);
        let mut rec = rec;
        if let Some(h) = rec.ref_get(repo, "main")? {
            snap[0] = h;
        }
        let mut p = ProjectedStore::new(rec, "petgraph", "observer");
        p.serve_refs(&snap, &vec!["main".to_string(); snap.len()])?;
        say("READY");
        wait_word("COMMITTED")?;
        let t0 = Instant::now();
        let mut moved = 0;
        while t0.elapsed().as_secs_f64() < 10.0 {
            moved = p.sync_refs()?;
            if moved > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let visible_s = t0.elapsed().as_secs_f64();
        let (h0, f0, _) = p.counters();
        let q1 = p.q1_paths(pr["category"].as_i64().unwrap(), 6, &[])?.digest();
        let at = p.last_snap.clone();
        let q6 = p.q6_neighbourhood(pr["entity"].as_i64().unwrap(), &[])?.digest();
        let (h1, f1, _) = p.counters();
        let check = p.check_against(&at)?;
        say(&format!("RESULT {}", json!({"moved": moved, "visible_s": visible_s, "snap": at, "q1": q1, "q6": q6, "hits": h1 - h0, "fallbacks": f1 - f0, "rebuild_check": check, "events": p.drain_events()})));
    });
    Ok(())
}

/// Lifecycle tests: ensure the managed server is running (start or reuse) and optionally hold
/// a query open.
fn pg_start(store: &str, a: &BTreeMap<String, String>) -> Result<()> {
    let c = Cluster::new(store, &pg_bin()?);
    let t = Instant::now();
    let r = c.ensure_running();
    let mut out = json!({"elapsed_s": t.elapsed().as_secs_f64()});
    match r {
        Ok(rep) => out["start"] = json!(rep),
        Err(e) => out["error"] = json!(format!("{e:#}")),
    }
    if let Some(hold) = a.get("hold") {
        say(&format!("STARTED {out}"));
        let mut cl = c.connect()?;
        say("HOLDING");
        let r = cl.query_one(&format!("SELECT pg_sleep({hold})::text, 1"), &[]);
        out["hold_ok"] = json!(r.is_ok());
        if let Err(e) = r {
            out["hold_error"] = json!(e.to_string());
        }
    }
    say(&format!("RESULT {out}"));
    Ok(())
}
