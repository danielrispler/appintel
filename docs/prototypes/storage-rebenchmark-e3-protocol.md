# E3: corrected storage re-benchmark, pre-registration protocol

Status: **draft**, not yet approved (review R0, section 9). Date: 2026-12-10. Ticket: "E3: corrected storage benchmark" (#77). The decision is taken in #79. Authorised by decision 0014 (`../decisions/0014-audit-remediation-narrower-poc-and-reopened-decisions.md`, item 3), which reopens 0001. The defects are assessed in `../reviews/2026-12-10-audit-assessment.md` §1. Code: `prototypes/storage-bench/` at commit `cc1cd87`. Original evidence: `storage-benchmark-results.md`.

Marks: **[V]** verified by reading source or output (file:line or command named), **[V-audit]** verified in the audit assessment (`../reviews/2026-12-10-audit-assessment.md` §1, #73) and not re-checked here, **[VC]** vendor claim, **[A]** assumption, **[P]** proposal. Everything in sections 7 and 8 is [P] until R0 approves it. Once approved, this file is frozen: its commit hash is written to `results-e3/protocol-commit.txt`. Any later change is recorded in the results as a deviation, with the reason.

## 1. The decision this feeds

#79 has three possible outcomes:

- **(a)** SQLite in the local CLI and server PostgreSQL in hosted mode, both behind the `Store` trait.
- **(b)** PostgreSQL in every mode: `postgresql_embedded` locally, with a lifecycle manager we own, and a server when hosted.
- **(c)** Inconclusive, settled by the tie-breaker in section 8.

**E3 recommends; it does not decide.** The gates and the scoring in sections 7 and 8 produce a recommendation to the owner in #79. The owner takes the decision there.

**Not in question:** the petgraph projection, unit versions with checkpoint+delta manifests, the `Store` trait with its contract tests and reference implementation, and no graph database.

**What still stands from the original run.** The projection's speed (§4.1), the 0.31 s rebuild, the single-user relational latencies (§4.3) and the disk figures (§4.5). The projection bug did not touch these [V-audit].

**What is invalid:**
- every projection number in D2 and D3, which were really SQL numbers;
- the D3 scaling claim. Measured from the raw JSON: PostgreSQL went 2.8–3.7× from 1 to 8 writers and SQLite 0.77–1.15×, not 3.5–5× [V: `results/{M,L}-synthetic-final.json`, `d3[*].commits_per_s`, over `pg`, `pg-delta`, `pg+petgraph` and the three SQLite candidates]. The assessment reports 2.7–3.7× and 0.70–1.15×; the small difference is in which candidates are counted, and both refute 3.5–5×;
- the cold-start label. pg+petgraph at L is 0.135 s start plus 0.295 s build and first Q1, about 0.43 s [V: `L-synthetic-final.json`, `cold_start`];
- the `sqlite-delta` second-process reader, which queried an empty flat manifest [V: `harness.rs:1012`].

**D3 cannot separate (a) from (b).** Hosted mode is server PostgreSQL in both outcomes. D3 is therefore measured only to correct the record, and it is the first workload cut when time runs short. Local concurrency is decided by D2 and the CLI-shaped test [P].

## 2. Hypotheses

Each hypothesis is stated with the result that would refute it.

- **H1 (correctness).** With the fixes in place, every graph read at the served branch head is answered from the projection (`fallbacks_to_sql = 0` at served heads). The incremental projection also equals a full rebuild after every phase. *Refuted by* any fallback at a served head, any mismatch with the reference, or any rebuild inequality.
- **H2 (local latency).** Both candidates meet every threshold in section 8 on L and on Cal.com. Projection reads differ by less than 2× between them, because the projection code is the same [A]. *Refuted by* a missed threshold.
- **H3 (CLI concurrency).** Both candidates finish the CLI-shaped test at N ≤ 8 with no failures. SQLite's single writer raises p95 at N = 8, but stays within the threshold [A].
- **H4 (crash).** Both candidates come back after `kill -9` with no acknowledged commit lost and a clean integrity check. PostgreSQL gets there only because of its lifecycle handling: an orphaned postmaster and a stale `postmaster.pid` [A].
- **H5 (footprint).** Embedded PostgreSQL costs a download of at least 250 MB and ships ad-hoc-signed third-party binaries. Bundled SQLite adds less than 5 MB to our binary [A; 261 MB measured in §4.6].
- **H6 (hosted proxy, does not decide).** Measured in 20 s windows, PostgreSQL's commit rate grows 2.5–4× from k = 1 to 8 while SQLite's stays at or below 1.3× [A].

## 3. Candidates

| Id | Record store | Settings |
|---|---|---|
| `sqlite-delta+petgraph` | SQLite, `rusqlite` 0.43 bundled (version recorded) | WAL; `synchronous=NORMAL`; `temp_store=MEMORY`; `busy_timeout` 5 s; `BEGIN IMMEDIATE` for writes (already `sqlite.rs:509`); 128 MiB cache; `journal_size_limit` 64 MiB; `wal_checkpoint(TRUNCATE)` between phases and between D3 windows |
| `pg-delta+petgraph` | PostgreSQL 17 through `postgresql_embedded` 0.22 | `fsync=on`, `synchronous_commit=on` (set explicitly; the crate's default is `-F`, fsync off [V-audit]); ANALYZE after bulk writes; the lifecycle in F9 |

Both candidates use checkpoint+delta manifests with K = 64, as in the original run, and the `step` SQL variant wherever SQL serves a graph step.

**Durability is not symmetric.** SQLite with WAL and `synchronous=NORMAL` survives a process crash but can lose its last commits on power loss [VC: SQLite docs]. PostgreSQL syncs at every commit. A sensitivity arm reruns W2 and the CLI-shaped test with SQLite `synchronous=FULL`, so the price of closing that gap is visible.

**Excluded, with reasons:**

- **Plain `sqlite-delta` and `pg-delta`.** Their SQL graph numbers from the original run are still valid. No question in #79 needs them. Leaving them out saves about 25 min per run [V: `wall_s` in `L-synthetic-final.json`].
- **A server-PostgreSQL arm.** Server and embedded PostgreSQL are the same binary running the same SQL. Hosted performance depends on Linux, the hardware and the network, none of which this Mac can stand in for. Migration cost is a question about code: the dialect diff, plus whether one contract suite passes on both engines. If (a) is chosen, running the contract suite on server PostgreSQL becomes an implementation task, not part of E3.
- **Flat manifests and the graph databases.** Already decided.
- **Sentry.** Cal.com supplies the real structure, and the time-box does not allow both.

## 4. Fixes required, each proved by a test

No run counts until every test below passes and review R1 has signed off.

| # | Fix | Test that proves it |
|---|---|---|
| F1 | The projection serves a named ref, a (repo, branch) head. It advances only when that ref moves, and the delta is computed from the served head to the new head. Today it advances on any commit whose first parent is a served head, so a feature commit takes over the served snapshot [V: `projected.rs:215-235`]. | Replay `w2_merge`. After each feature commit, the served snapshot is unchanged. After each merge, it equals the main head. Every post-W2 read records 0 fallbacks. |
| F2 | Incremental merge update. This comes from F1's diff against the served head. | After every merge, the incremental projection equals a rebuild: edges with status, node flags, and Q5 leaks. |
| F3 | The freshness check and the read take one guard. Today the check and the read take the lock separately [V: `projected.rs:84-91`]. | A stress test: one thread moves the served ref 1,000 times while 4 readers run Q1 reach. Each result is tagged with the snapshot it was served from and must equal the reference for that snapshot. |
| F4 | Nodes added by a delta get their host and category flags. Today they are set to false [V: `petgraph_proj.rs:44`]. | A delta that adds a new host and a new category node. Q5 must equal the rebuild. |
| F5 | The second-process reader opens the configured manifest. It opens Flat today [V: `harness.rs:1012`]. A PostgreSQL second-process reader is added. | On a delta store, the reader process returns a non-empty Q3 at the given snapshot that matches the reference. |
| F6 | Projection statistics are recorded once per real update. Today the merge loop records whatever the last update left [V: `harness.rs:622-624`]. | The number of recorded updates equals the number of served-ref moves, and the update sequence numbers are unique. |
| F7 | A rebuild-equality check runs after W2, after the merges, after D2, after D3, after the CLI test and after crash recovery. Today one check runs, after W2 [V: `harness.rs:633`]. | Deliberately skip one delta and confirm that the check fails. The original run used the same practice. |
| F8 | D3 is restructured: 20 s windows; writer chains long enough that none runs out (generated lazily); every connection opened before t0 (today the writers connect inside the timed region [V: `harness.rs:960-964`]); the `step` variant (the default is `cte` [V: `main.rs:47`]); a checkpoint between windows. | The results JSON asserts that no writer ran out of its chain, that each reader recorded at least 200 samples, and that the timed region contains no connects. |
| F9 | PostgreSQL lifecycle: <ul><li>the data directory under `~/Library/Application Support/appintel-e3/`, mode 0700;</li><li>a Unix socket in a 0700 directory outside any repository, with TCP off (`listen_addresses=''`) if the crate allows it [A]. If socket-only is impossible, the benchmark uses localhost TCP on a random port with a generated password. Whether socket-only works is recorded as a finding, because the security design depends on it;</li><li>start under an exclusive file lock, and reuse a running server;</li><li>detect a stale `postmaster.pid` by checking that the process is alive;</li><li>never stop the server on `Drop`;</li><li>`temporary=false`;</li><li>refuse a data directory that lacks our marker file (a planted directory would otherwise be used as is [V-audit]);</li><li>an explicit `stop` command.</li></ul> | (i) Two processes start at once: one server comes up and both connect. (ii) Process A exits while B is mid-query: B is unaffected. (iii) After `kill -9`, the stale pid file is recovered. (iv) A planted data directory is refused. |
| F10 | SQLite settings as in section 3. The disk report lists the `-wal` and `-shm` files separately. This tests the WAL explanation of the extra 3.1 GB at L, which is unverified. | The PRAGMA settings report shows the values. After `TRUNCATE`, the `-wal` file is at most `journal_size_limit`. |
| F11 | Cold start is measured in a fresh process, from spawn to the first answered query. The output fields are named for what they measure. | Review checks the field definitions against section 6. |
| F12 | Projection memory is measured with a counting global allocator. `est_bytes` is corrected for the 16-byte `(i64, u32)` alignment. | After the projection is dropped, the allocator count returns to its baseline within 1%. |
| F13 | `--out results-e3/`. The summary is generated from that directory only. | After a smoke run at S, `git status` shows no change under `results/`. |

**New subcommands:** `cli-op`, `crash-writer`, `cold-start`.

**Not fixed, because they cannot change the decision:** the per-frame allocations in the traversals (the same code serves both candidates) and the plan variance in PostgreSQL's Q2.

## 5. Workloads and datasets

**Datasets:**
- **L synthetic**, seed 42, as in the original run.
- **Cal.com real**, from `prototypes/storage-bench/data/real/cal.com/` in the main checkout. The SHA-256 of all four files is recorded in `env.json`.
- **S**, for smoke tests only. Never reported.

**Phases** (each candidate, each dataset):

| Phase | Content |
|---|---|
| P1 | W1 load and history replay, as in the original run. |
| P2 | Reads at the served head: Q1 paths and reach at 6 and 12 hops, Q3, Q4, Q5, Q6, Q7, Q2 edge diff. 5 warm-up and 30 timed calls. No SQL sweeps. |
| P3 | The W2 pools and merges. Staleness per update, then a rebuild-equality check. |
| P4 | Post-W2 reads at the new heads. Fallbacks must be 0. |
| P5 | D2 for 20 s: one writer on the served branch, 4 in-process readers, 1 second-process reader. Rebuild equality afterwards. |
| P6 | D3 with k ∈ {1, 2, 4, 8}: a 20 s window per k, 3 repetitions. Each writer on its own feature branch; 8 readers at the served main head; a checkpoint between windows. |
| P7 | The CLI-shaped test, N ∈ {1, 2, 4, 8}, 20 rounds each. For PostgreSQL, rounds 1–5 start with the server stopped and the rest with it running. In each round, N processes are released by a barrier file. Each process opens the store, commits one pre-generated commit changing 1% of files on its own branch, runs Q3 and Q6 at the new head, and exits. |
| P8 | Crash: 10 trials per variant. A writer process runs a burst of 1-file commits and is killed with SIGKILL at a seeded time 0.5–3 s in. Variants: SQLite, kill the writer. PostgreSQL: (i) kill the CLI only, leaving the postmaster orphaned; (ii) kill the postmaster; (iii) kill both. Then reopen through the normal open path. |
| P9 | Cold start: 10 repetitions in a fresh process. For PostgreSQL, with the server stopped (the gated case) and with it already running (reported for information only). |
| P10 | Install: 3 first runs from an empty tools directory, covering download, extraction, initdb and the first query. Signing inspected once. |

**Run order** alternates between candidates (A B B A) on an idle machine on mains power. The original hardware is used: Apple M5, 32 GB.

## 6. Metrics, defined exactly

| Metric | Definition |
|---|---|
| Read latency | p50 and p95 of the in-process wall time of one `Store` call, including the evidence fetch. 30 calls after 5 warm-ups. |
| Staleness | Per served-ref move: the time from the record store's commit returning to the projection serving the new head. p50, p95 and max, over all moves including merges. |
| Fallbacks | Graph calls at a served snapshot that were answered by SQL. Must be 0. Calls at non-served snapshots are counted separately. |
| Rebuild equality | Per phase: true when edges (key, status), node flags and Q5 leaks equal a fresh build. |
| W2 latency | p50 and p95 of `w2_commit`, by pool. |
| D2 | Reader p95 while idle and during writes, and their ratio. Writer commits/s. Retried errors and failed calls. |
| D3 | commits/s = commits completed inside the window divided by the window length. For each k: the mean and the min–max over the repetitions. Scaling = cps(8) / cps(1). Reader p95. Retries and failures. Peak WAL size. |
| CLI | Per process, the wall time from spawn to exit, measured by the parent, with the open, write and query phases measured inside. **Failure:** a non-zero exit, or an error surfaced to the caller. **Lock events:** SQLite busy retries; PostgreSQL lock waits over 1 s, serialization failures and deadlocks. After each round, all N commits must be present and Q3 must equal the reference. |
| Crash | Acknowledged commits lost: the writer prints each commit id after the commit returns, and the parent reads them from the pipe. Integrity: SQLite `PRAGMA integrity_check = ok`; for PostgreSQL, the server starts, reads equal the reference, and `pg_amcheck --heapallindexed` passes after `CREATE EXTENSION amcheck`. Both are in the bundle [V: `.tools/postgresql/17.12.0/bin/pg_amcheck` and `share/extension/amcheck.control` in the main checkout]. Recovery time: from spawning the reopening process to the first answered Q3. |
| Cold start | Spawn to the first answered Q3, and spawn to the first answered projection Q1 at 6 hops. For PostgreSQL the gate uses the server-stopped case; the server-running case is information only. The OS cache is warm, which is noted. |
| Disk | The main file plus `-wal` and `-shm` (SQLite), or the data directory (PostgreSQL), after each phase. The peak is also recorded. |
| Memory | Projection bytes from the counting allocator. Engine RSS, marked as overstated for PostgreSQL. |
| Install | Bytes downloaded and extracted. First-run seconds. For SQLite, the release binary size with and without the `sqlite` feature. The `codesign -dv --verbose=4` and `spctl -a -vv -t exec` output, verbatim. |
| Owned code | Non-empty lines of lifecycle code for each candidate, excluding tests, and the list of failure modes handled. |
| Dialect diff | SQL files that differ, and differing diff lines, both raw and after normalising placeholders (`$n` and `?n`) and casts. Engine-specific Rust lines. |

**Today's dialect diff:**
- 26 of 33 SQL files differ, 147 diff lines out of 439 SQL lines across both dialects [V: `cmp` and `diff -r sql/pg sql/sqlite`].
- After normalisation, 21 files and 127 lines differ [V: `sed` normalisation, scratch command].
- The backends are 727 lines (SQLite) and 808 lines (PostgreSQL) of Rust [V: `wc` in §4.7].

## 7. Non-performance criteria and how they are scored

Each criterion is scored **per outcome** ((a) or (b)): 0 = poor, 1 = acceptable, 2 = good. The rubrics and weights below are fixed before any run. Where a mitigation can fix a weakness (for example, pinning our own checksum), the score assumes the mitigation the PoC would actually ship, and the cost of that mitigation goes into N3 or N5. Every score cites its evidence.

| Criterion | Weight | 2 | 1 | 0 |
|---|---|---|---|---|
| N1 Installation | 15 | Nothing beyond our binary; under 10 MB added | One automated download of at most 300 MB; first run under 60 s; works offline afterwards | Manual steps, a Gatekeeper prompt, or a first run over 60 s |
| N2 Supply chain | 15 | Built from source by us, or officially signed | Third-party binaries pinned to a SHA-256 we record ourselves | Integrity only from a checksum in the same release, with ad-hoc signatures (today's `postgresql_embedded` path [V-audit]) |
| N3 Lifecycle code owned | 15 | Opening a file only | At most 300 lines, and every F9 failure-mode test passes | Over 300 lines, or any failure-mode test fails |
| N4 Reliability | 20 | No failures in P7 and P8; recovery under 2 s | No failures; recovery under 10 s | Any failure (this is also a gate) |
| N5 Maintenance | 10 | One dialect; an engine upgrade is a dependency bump | One extra recurring task, such as PostgreSQL major-version upgrades of local data directories through `pg_upgrade` or dump and restore [VC: PostgreSQL docs] | Two or more recurring tasks |
| N6 Migration cost to hosted | 15 | The same dialect and adapter in both modes | Two adapters; normalised diff at most 25% of SQL lines; one contract suite covers every `Store` operation on both engines | Otherwise |
| N7 Local performance | 10 | Every threshold met with at least 2× headroom | Every threshold met | A threshold missed (this is also a gate) |

Score = Σ(weight × score) / 2, out of 100. A performance difference counts as material only when it is at least 2× **and** the min–max ranges over at least 3 repetitions do not overlap.

## 8. Decision criteria, set in advance

**Gates.** A candidate that fails any gate cannot be chosen, unless the failure is a defect in the benchmark (stopping condition S3).

- **G1 correctness:** no reference mismatches, `fallbacks_to_sql = 0` at served heads, and rebuild equality after every phase.
- **G2 CLI:** no failures in any round, at any N, and every commit present afterwards.
- **G3 crash:** no acknowledged commit lost, integrity passes, and reads after reopening equal the reference, in every trial.
- **G4 local latency**, at L and on Cal.com, for a local CLI [P; judgement, not user research]. All values are p95 unless marked.

  | Measure | Limit |
  |---|---|
  | Q1 paths, 6 hops | ≤ 100 ms |
  | Q1 paths, 12 hops | ≤ 500 ms |
  | Q3, Q4, Q6 | ≤ 100 ms |
  | Q5 (p50) | ≤ 10 s |
  | Staleness | ≤ 50 ms |
  | W2 small commit | ≤ 100 ms |
  | Cold start to first projection answer, server stopped | ≤ 2 s |
  | CLI per process, N = 1 | ≤ 1 s |
  | CLI per process, N = 8 | ≤ 5 s |
  | D2 reader during writes | ≤ 1 s |

- **G5 install:** starts from a clean state as a normal user, with no manual step and no Gatekeeper block.

**Choosing the outcome:**

1. If only one candidate passes every gate, recommend its outcome.
2. If neither passes, stop. Report, and make no recommendation.
3. If both pass, compare the section 7 totals:
   - recommend (a) if its total is at least 10 points above (b)'s;
   - recommend (b) if its total is at least 10 points above (a)'s;
   - otherwise the result is **(c) inconclusive**, and the tie-breaker applies.
4. **Tie-breaker: recommend (b), one SQL dialect, and flag the result to the owner as a tie.** 0001's non-numeric reason, one dialect for the product's life, remains a legitimate preference [P; 0001 "Considered options"]. The owner weighs avoiding a costly later migration above local simplicity [V: map #1, standing notes: "avoiding a costly migration outweigh simplicity"; decision 0014, rejected option "SQLite chosen on the audit's evidence"]. A single dialect also cannot be weakened by later drift between two adapters.
5. **Sensitivity check:** the write-up says whether the recommendation flips when any one weight moves by ±5 points. If it does, the result is reported as fragile, treated like a tie: recommend (b) and flag it to the owner.
6. **D3 decides nothing.** It is reported only to correct 0001's scaling claim.

## 9. Independent review checkpoints

Codex (a different model family, on subscription) does R1 and R2, and reviews the protocol for R0. If Codex cannot do one of them, a fresh Claude agent that did not write the code does it.

- **R0, before any code.** The owner's approval of this protocol, including its weights and thresholds, is delegated to the architect, together with a Codex review of the protocol. The file is then frozen.
- **R1, code review of the fixes, before any counted run.** The reviewer gets the diff, this protocol and the audit list. For each of F1–F13, the reviewer confirms the fix and that its test would fail without it, runs `cargo test` and the S smoke test, and writes `results-e3/review/R1-code-review.md`. Runs made before sign-off are discarded.
- **R2, verification of the raw results, after the runs.** The reviewer recomputes every number in the write-up from the raw JSON with a script. It checks the validity assertions: fallbacks, rebuild equality, writers not running out of their chains, sample counts, and the absence of any change under `results/`. It confirms that each conclusion cites a raw value, then writes `results-e3/review/R2-results-verification.md`. Any discrepancy blocks the write-up.

## 10. Stopping conditions and time-box

**Time-box:** at most 1.5 working days (12 h) from approval to results. Budget: fixes and tests 4 h, R1 1 h, runs at most 4 h of machine time, R2 and the write-up 3 h. No new research phase. No tuning beyond the settings in section 3.

| Condition | Action |
|---|---|
| **S1** A candidate fails a gate because of a real engine or lifecycle property | Stop measuring it. Finish only the other candidate's gates. |
| **S2** The outcome is already determined by gates and scores, and no remaining run could change any score by enough to cross the 10-point band | Stop and write up. |
| **S3** A benchmark bug is found during the runs | Stop. Fix it, get R1 on that fix, and move the affected runs to `discarded/` with the reason. |
| **S4** The time-box is exhausted | Stop. Report outcome (c), naming what is missing. |

**Order, so that cuts fall last on what matters least:**
1. the gates: P7, P8, P9, P10 and the correctness phases at L;
2. the L performance phases;
3. Cal.com;
4. D3.

## 11. Threats to validity

- **One machine.** One Mac, warm OS cache (purging it needs sudo).
- **Crash tests cover process crashes only.** On macOS, `fsync` does not flush the drive cache [VC: Apple and SQLite docs], so `kill -9` tests process crashes, not power loss.
- **Asymmetric durability.** See section 3; the sensitivity arm shows its cost.
- **Partly synthetic data.** Content is synthetic. Cal.com supplies only structure and history.
- **Process placement.** SQLite runs inside the harness process. PostgreSQL pays the IPC cost.
- **The thresholds and the N1/N2/N5 rubrics are judgement** [P]. R0 exposes them to the architect and the Codex reviewer before the runs.
- **The implementer of the fixes runs the benchmark.** R1 and R2 mitigate this.
- **The lifecycle manager is prototype code.** Its line count understates the production cost [A].
- **D3 is a weak proxy for hosted mode.** One machine, an embedded server, no network.

## 12. Outputs and raw-results layout

Everything goes under `prototypes/storage-bench/results-e3/`. The existing `results/` directory is never written.

```
results-e3/
  protocol-commit.txt      hash of this file at freeze
  env.json                 machine, OS, rustc, crate/SQLite/PostgreSQL versions, dataset SHA-256
  raw/<dataset>-<candidate>-rep<k>.{json,log}
  cli/  crash/  coldstart/  install/  d3/     per-test raw JSON
  discarded/               runs invalidated, each with a reason file
  review/R1-code-review.md  review/R2-results-verification.md
  summary.md               generated from results-e3/ only
```

The write-up goes to `docs/prototypes/storage-rebenchmark-e3-results.md`. Supersession notes on the original results and on 0001 belong to #86 and #79.

## 13. Cost

**$0.** No Anthropic API calls. Reviews run on subscription CLIs (decision 0012). The PostgreSQL archive downloads (about 261 MB × 3 first-run repetitions) come from GitHub. Everything else is local machine time.
