//! Storage benchmark for AppIntel (throwaway measurement prototype; see DESIGN.md).

mod backends;
mod e3;
mod gen;
mod harness;
mod model;
mod real;
mod reference;
mod report;
mod store;

use anyhow::Result;
use clap::{Parser, Subcommand};
use model::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(about = "AppIntel storage benchmark (measurement prototype)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate (or load) a dataset and run the candidates.
    Run {
        /// S, M, L (synthetic) or R (real graphs under data/real)
        #[arg(long, default_value = "S")]
        size: String,
        #[arg(long, default_value = "sqlite,pg,pg+petgraph")]
        candidates: String,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = 30)]
        iters: usize,
        #[arg(long, default_value_t = 5)]
        warmup: usize,
        /// hop limits for the Q1 sweep, e.g. 2..12
        #[arg(long, default_value = "2..12")]
        hops: String,
        /// SQL graph formulations to measure
        #[arg(long, default_value = "cte,temp,step")]
        variants: String,
        #[arg(long, default_value = "cte")]
        default_variant: String,
        #[arg(long, default_value_t = 60)]
        sweep_limit_s: u64,
        #[arg(long)]
        skip_d2: bool,
        #[arg(long)]
        skip_d3: bool,
        #[arg(long)]
        keep_data: bool,
        #[arg(long, default_value_t = 20)]
        d2_secs: u64,
        /// real repositories for --size R (default: all complete ones under data/real)
        #[arg(long)]
        real_repos: Option<String>,
        /// label added to the results file name (e.g. a manifest experiment)
        #[arg(long)]
        label: Option<String>,
    },
    /// Print dataset statistics and reference Q1 path counts (for tuning the generator).
    GenStats {
        #[arg(long, default_value = "S")]
        size: String,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = 8)]
        max_hops: u32,
        #[arg(long)]
        real_repos: Option<String>,
    },
    /// Internal: a reader in a second OS process (D2, SQLite).
    ReaderProc {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        params: PathBuf,
        #[arg(long)]
        secs: u64,
    },
    /// Regenerate results/summary.md from results/*.json.
    Summary,
    /// E3 (docs/prototypes/storage-rebenchmark-e3-protocol.md): selftest | fixture | run | cli |
    /// crash | cold | summary. Output under --out only.
    E3 {
        action: String,
        #[arg(long, default_value = "S")]
        size: String,
        #[arg(long, default_value = "sqlite")]
        cand: String,
        /// SQLite durability: full (gated) or normal (information only)
        #[arg(long, default_value = "full")]
        sync: String,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = 0)]
        rep: usize,
        #[arg(long, default_value = "results-e3")]
        out: PathBuf,
        #[arg(long, default_value_t = 20.0)]
        d2_secs: f64,
        #[arg(long, default_value_t = 10.0)]
        d2_idle_secs: f64,
        #[arg(long)]
        d3: bool,
        #[arg(long, default_value_t = 20.0)]
        d3_secs: f64,
        #[arg(long, default_value_t = 30)]
        min_reader_samples: usize,
        #[arg(long, default_value_t = e3::CLI_ROUNDS)]
        rounds: usize,
        #[arg(long, default_value = "1,4,8")]
        ns: String,
        #[arg(long, default_value_t = 10)]
        trials: usize,
        #[arg(long, default_value_t = 20)]
        reps: usize,
        /// selftest: also run the PostgreSQL lifecycle tests and the P7 smoke
        #[arg(long)]
        pg: bool,
        #[arg(long)]
        keep: bool,
        /// P10 trials per invocation (3 registered; 1 for each near-threshold rerun)
        #[arg(long, default_value_t = 3)]
        install_runs: usize,
    },
    /// Internal: an E3 child process.
    #[command(name = "e3-child")]
    E3Child {
        kind: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<String>,
    },
}

#[global_allocator]
static ALLOC: e3::alloc::Counting = e3::alloc::Counting;

fn root() -> PathBuf {
    e3::root()
}

fn load_dataset(size: &str, seed: u64, real_repos: Option<&str>) -> Result<gen::Dataset> {
    if size == "R" {
        let repos: Vec<String> = match real_repos {
            Some(r) => r.split(',').map(|s| s.trim().to_string()).collect(),
            None => real::available(&root()),
        };
        real::load(&root(), &repos, seed)
    } else {
        Ok(gen::generate(size, seed))
    }
}

pub fn dataset_stats(ds: &gen::Dataset, rf: &reference::Reference) -> Value {
    let snap = &ds.snap_hist;
    let ids = rf.snap_claim_ids(snap);
    let edges = rf.snap_edges(snap);
    let all = reference::all_writes(ds);
    let hist: Vec<&CommitWrite> = ds.initial.commits.iter().chain(ds.history.iter()).collect();
    let flat_rows: usize = hist.iter().map(|c| c.manifest.len()).sum();
    let delta_only: usize = hist.iter().map(|c| if c.parents.is_empty() { c.manifest.len() } else { c.delta.len() }).sum();
    let cp_delta: usize = hist.iter().map(|c| if c.is_checkpoint() { c.manifest.len() } else { c.delta.len() }).sum();
    let merges = ds.history.iter().filter(|c| c.kind == CommitKind::Merge).count();
    let mut files: Vec<usize> = ds.history.iter().filter(|c| c.kind != CommitKind::Merge).map(|c| c.changed_files).collect();
    files.sort();
    let pct = |p: f64| files.get(((p * files.len() as f64) as usize).min(files.len().saturating_sub(1))).cloned().unwrap_or(0);
    let mean = files.iter().sum::<usize>() as f64 / files.len().max(1) as f64;
    json!({
        "name": ds.name,
        "seed": ds.seed,
        "notes": ds.synthetic_notes,
        "repos": ds.initial.base.repos.len(),
        "entities": ds.initial.base.entities.len(),
        "units_file": ds.initial.base.units.iter().filter(|u| u.kind == UnitKind::File).count(),
        "units_flow": ds.initial.base.units.iter().filter(|u| u.kind == UnitKind::Flow).count(),
        "claims_at_snapshot": ids.len(),
        "relation_claims_at_snapshot": edges.len(),
        "relation_claims_retracted": edges.iter().filter(|e| e.status == Status::Retracted).count(),
        "commits_history": ds.history.len(),
        "merge_commits": merges,
        "merge_share": harness::round3(merges as f64 / ds.history.len().max(1) as f64),
        "files_changed_per_commit": {"median": pct(0.5), "mean": harness::round3(mean), "p95": pct(0.95), "max": files.last()},
        "total_rows_all_writes": all.iter().map(|c| c.row_count()).sum::<usize>() + ds.initial.base.entities.len() + ds.initial.base.units.len(),
        "claims_total_after_history": hist.iter().map(|c| c.claims.len()).sum::<usize>() + ds.initial.eval.iter().map(|c| c.claims.len()).sum::<usize>(),
        "evidence_total_after_history": hist.iter().map(|c| c.evidence.len()).sum::<usize>(),
        "manifest_rows_flat": flat_rows,
        "manifest_rows_delta_per_commit_against_first_parent": delta_only,
        "manifest_rows_checkpoint_plus_delta": cp_delta,
        "checkpoint_every": gen::CHECKPOINT_EVERY,
        "snap_hist": ds.snap_hist,
        "params": ds.params,
    })
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::ReaderProc { db, params, secs } => {
            #[cfg(feature = "sqlite")]
            harness::reader_proc(&db, &params, secs)?;
            #[cfg(not(feature = "sqlite"))]
            let _ = (db, params, secs);
            Ok(())
        }
        Cmd::Summary => report::write_summary(&root()),
        Cmd::E3Child { kind, rest } => {
            let mut a = std::collections::BTreeMap::new();
            let mut it = rest.iter();
            while let Some(k) = it.next() {
                if let Some(k) = k.strip_prefix("--") {
                    a.insert(k.to_string(), it.next().cloned().unwrap_or_default());
                }
            }
            e3::child::main(&kind, &a)
        }
        Cmd::E3 { action, size, cand, sync, seed, rep, out, d2_secs, d2_idle_secs, d3, d3_secs, min_reader_samples, rounds, ns, trials, reps, pg, keep, install_runs } => {
            let out = if out.is_absolute() { out } else { root().join(out) };
            std::fs::create_dir_all(&out)?;
            let c = e3::Cand::parse(&cand, &sync)?;
            let ns: Vec<usize> = ns.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let v = match action.as_str() {
                "selftest" => e3::selftest::selftest(&out, &size, seed, pg)?,
                "fixture" => e3::run::fixture(c, &size, seed)?,
                "run" => e3::run::run(&e3::run::RunOpts { out: out.clone(), size, seed, cand: c, rep, d2_secs, d2_idle_secs, d3, d3_secs, min_reader_samples, keep })?,
                "cli" => e3::procs::cli(c, &size, seed, &out, rounds, &ns, rep)?,
                "crash" => e3::procs::crash(c, &size, seed, &out, trials, rep)?,
                "cold" => e3::procs::cold(c, &size, seed, &out, reps, rep)?,
                "migrate" => e3::migrate::migrate(&size, seed, &out)?,
                "install" => e3::procs::install(c, &out, install_runs, rep)?,
                "summary" => e3::summary::summary(&out)?,
                other => anyhow::bail!("unknown e3 action {other}"),
            };
            // `ok` is false when the action errored or any gate or validity check in its output failed
            let bad = |k: &str| v.get(k).is_some_and(|x| x == &json!(false));
            let ok = v.get("error").is_none() && !["g1_pass", "g2_pass", "g3_pass", "all_valid", "ok", "verified"].iter().any(|k| bad(k)) && v.get("failures").and_then(|f| f.as_array()).is_none_or(|a| a.is_empty()) && v.get("invalid").is_none();
            println!("{}", serde_json::to_string(&json!({"action": action, "ok": ok}))?);
            if !ok {
                std::process::exit(3);
            }
            Ok(())
        }
        Cmd::GenStats { size, seed, max_hops, real_repos } => {
            let t = Instant::now();
            let ds = load_dataset(&size, seed, real_repos.as_deref())?;
            eprintln!("generated in {:.1}s", t.elapsed().as_secs_f64());
            let mut rf = reference::Reference::new(&ds);
            let mut st = dataset_stats(&ds, &rf);
            st["params"] = Value::Null;
            println!("{}", serde_json::to_string_pretty(&st)?);
            use store::Reads;
            for c in ds.params.categories.clone() {
                let mut line = format!("category {c}:");
                for h in 2..=max_hops {
                    let t = Instant::now();
                    let p = rf.q1_paths(c, h, &ds.snap_hist)?;
                    line += &format!(" h{h}={} ({:.0}ms)", p.paths.len(), t.elapsed().as_secs_f64() * 1e3);
                }
                println!("{line}");
            }
            let l = rf.q5_any_leak(&ds.snap_hist)?;
            println!("q5 pairs: {}", l.len());
            Ok(())
        }
        Cmd::Run { size, candidates, seed, iters, warmup, hops, variants, default_variant, sweep_limit_s, skip_d2, skip_d3, keep_data, d2_secs, real_repos, label } => {
            let (a, b) = hops.split_once("..").unwrap_or((&hops, &hops));
            let hops: Vec<u32> = (a.parse()?..=b.parse()?).collect();
            let opts = harness::Opts {
                root: root(),
                iters,
                warmup,
                hops,
                variants: variants.split(',').map(String::from).collect(),
                default_variant,
                sweep_limit: Duration::from_secs(sweep_limit_s),
                skip_d2,
                skip_d3,
                keep_data,
                d2_secs,
                quick: false,
            };
            let t = Instant::now();
            let ds = load_dataset(&size, seed, real_repos.as_deref())?;
            let gen_s = t.elapsed().as_secs_f64();
            eprintln!("dataset {size} ready in {gen_s:.1}s");
            let rf = reference::Reference::new(&ds);
            let stats = dataset_stats(&ds, &rf);
            eprintln!("dataset: {}", serde_json::to_string(&json!({"claims_at_snapshot": stats["claims_at_snapshot"], "relation": stats["relation_claims_at_snapshot"], "flat": stats["manifest_rows_flat"], "cp_delta": stats["manifest_rows_checkpoint_plus_delta"]}))?);
            let mut rc = harness::RefCache::new(rf);
            let dataset_label = if size == "R" { "real" } else { "synthetic" };
            let fname = match &label {
                Some(l) => format!("{size}-{dataset_label}-{l}.json"),
                None => format!("{size}-{dataset_label}.json"),
            };
            let out = root().join("results").join(&fname);
            std::fs::create_dir_all(root().join("results").join("raw"))?;
            let mut doc: Value = std::fs::read_to_string(&out).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
            if doc["meta"]["seed"] != json!(seed) {
                doc = json!({});
            }
            doc["meta"] = report::machine_meta(seed, &size, gen_s);
            doc["dataset"] = stats;
            if doc["candidates"].is_null() {
                doc["candidates"] = json!({});
            }
            let logpath = root().join("results").join("raw").join(format!("{}.log", fname.trim_end_matches(".json")));
            let mut logf = std::fs::OpenOptions::new().create(true).append(true).open(&logpath)?;
            let mut log = |m: &str| {
                use std::io::Write;
                eprintln!("{m}");
                let _ = writeln!(logf, "{m}");
            };
            for cand in candidates.split(',') {
                let mut ctx = harness::Ctx { ds: &ds, rc: &mut rc, opts: &opts, log: &mut log };
                let t = Instant::now();
                let r = match harness::run_candidate(&mut ctx, cand, &format!("{size}")) {
                    Ok(mut r) => {
                        r["wall_s"] = json!(harness::round3(t.elapsed().as_secs_f64()));
                        r
                    }
                    Err(e) => {
                        log(&format!("!! {cand} failed: {e:#}"));
                        json!({"candidate": cand, "error": format!("{e:#}"), "wall_s": t.elapsed().as_secs_f64()})
                    }
                };
                doc["candidates"][cand] = r;
                std::fs::write(&out, serde_json::to_string_pretty(&doc)?)?;
                log(&format!("== {cand} done in {:.1}s, results in {}", t.elapsed().as_secs_f64(), out.display()));
            }
            report::write_summary(&root())?;
            Ok(())
        }
    }
}
