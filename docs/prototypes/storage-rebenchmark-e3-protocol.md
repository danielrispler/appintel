# E3: corrected storage re-benchmark, pre-registration protocol

Status: **revision 5, frozen for the counted runs.** R0 (protocol) and R1 (code) are accepted (section 9). Date: 2026-12-10. Ticket: "E3: corrected storage benchmark" (#77). The decision is taken in #79. Decision 0014 authorises the experiment (`../decisions/0014-audit-remediation-narrower-poc-and-reopened-decisions.md`, item 3) and reopens 0001. The defects are assessed in `../reviews/2026-12-10-audit-assessment.md` §1. Code: `prototypes/storage-bench/` (the E3 harness is `src/e3/`).

Marks: **[V]** verified by reading source or output (file, line or command named). **[V-audit]** verified in the audit assessment and not re-checked here. **[VC]** vendor claim. **[A]** assumption. **[P]** proposal. Sections 6 to 10 are [P] until R0 approves them. Once approved, this file is frozen: its commit hash goes into `results-e3/protocol-commit.txt`, and any later change is recorded in the results as a deviation, with the reason.

**Hard cap: E3 takes at most 3 working days in total, including the fixes.** It is not a research phase. Decision-bearing cells are protected, and D3 is cut first.

## 1. The decision this feeds

#79 has three possible outcomes:

- **(a)** SQLite in the local CLI and server PostgreSQL in hosted mode, both behind the `Store` trait.
- **(b)** PostgreSQL in every mode: `postgresql_embedded` binaries locally, with a lifecycle manager we own, and a server when hosted.
- **(c)** No recommendation yet: a measured tie, or incomplete evidence. Section 8 separates the two.

**E3 recommends; it does not decide.** The gates and the scorecard produce a recommendation to the owner in #79, who takes the decision there.

**Not in question:** the petgraph projection, unit versions with checkpoint+delta manifests, the `Store` trait with its contract tests and reference implementation, and no graph database.

**Still valid from the original run:** the projection's speed (§4.1), the 0.31 s rebuild, the single-user relational latencies (§4.3) and the disk figures (§4.5) [V-audit].

**Invalid:**
- every D2 and D3 projection number, which were really SQL numbers;
- the cold-start label. The true figure is 0.135 + 0.295 ≈ 0.43 s for pg+petgraph at L [V: `results/L-synthetic-final.json`, `cold_start`];
- the `sqlite-delta` second-process reader, which read an empty flat manifest [V: `harness.rs:1012` at `cc1cd87`];
- the scaling claim in 0001. The table below replaces both 0001's "3.5–5×" and the assessment's "2.7–3.7× / 0.70–1.15×".

Scaling from 1 to 8 writers is `commits_per_s` at k = 8 divided by the value at k = 1, taken from `d3[*]` [V: `results/{M,L}-synthetic-final.json`].

| Arm | M: k=1 → k=8 (commits/s) | M ratio | L: k=1 → k=8 (commits/s) | L ratio |
|---|---|---|---|---|
| pg | 32.3 → 91.9 | 2.84 | 19.0 → 68.1 | 3.59 |
| pg+petgraph | 29.9 → 95.8 | 3.21 | 22.4 → 64.2 | 2.86 |
| pg-delta | 44.0 → 152.8 | 3.47 | 26.7 → 99.7 | 3.74 |
| sqlite | 19.7 → 16.0 | 0.82 | 13.0 → 13.9 | 1.07 |
| sqlite+petgraph | 21.6 → 16.6 | 0.77 | 12.3 → 14.1 | 1.15 |
| sqlite-delta | 36.4 → 32.3 | 0.89 | 19.9 → 20.0 | 1.00 |

PostgreSQL therefore scaled 2.8–3.7× and SQLite 0.77–1.15×. These ranges cover every arm of each engine at M and L, so the assessment's 0.70 is not reproduced by any arm; the architect will correct the assessment. These figures come from 6-commit windows and are only a historical correction.

**D3 cannot separate (a) from (b),** because hosted mode is server PostgreSQL in both. It is measured only if time remains, and it is cut first.

## 2. Hypotheses and how they are refuted

Absolute limits and between-engine comparisons are refuted separately.

| Id | Hypothesis | Refuted by |
|---|---|---|
| H1 | With the fixes, the projection answers every graph read at the served head, and an incremental update equals a fresh build at the harness's independently tracked heads after every phase. | Any G1 failure (section 8). |
| H2a | Both candidates meet every absolute limit of G4. | Any G4 cell over its limit. |
| H2b | Projection reads differ by less than 2× between the candidates [A], because the projection code is the same. | A material difference (section 7) on any projection read. H2b does not gate; it is reported. |
| H3 | Both finish the CLI-shaped test with no failures. | Any G2 failure. |
| H4 | Both survive `kill -9` with no acknowledged write lost. | Any G3 failure. |
| H5 | Embedded PostgreSQL adds a download of at least 50 MB, compressed; bundled SQLite adds under 5 MB to the binary [A]. | The measurements of section 6. Informs N1 only. |

## 3. Candidates and the durability contract

**The durability contract (frozen).** An acknowledged commit must survive a process crash and an OS crash. That makes these settings the gated configurations:

| Id | Settings (read back on every connection type and recorded) |
|---|---|
| `sqlite-delta+petgraph` | SQLite through `rusqlite` 0.43 with bundled SQLite 3.54.1 [V: self-test settings]. WAL; **`synchronous=FULL`**; `temp_store=MEMORY`; `journal_size_limit` 64 MiB; `busy_timeout` 5 s; `BEGIN IMMEDIATE` writes; 128 MiB cache; `step` SQL formulation. |
| `pg-delta+petgraph` | PostgreSQL 17.12 binaries installed by `postgresql_embedded` 0.22, run by our lifecycle (F9). `fsync=on`; `synchronous_commit=on`; Unix socket only; `peer` authentication; ANALYZE after bulk writes; `step` SQL formulation. |

Both candidates use checkpoint+delta manifests with K = 64.

`sqlite-delta+petgraph[normal]` (`synchronous=NORMAL`) runs P1 to P5 and P7 **for information only**. It is never eligible.

The process tests (CLI-shaped, crash, cold start) cannot exercise an OS crash or power loss. On macOS, `fsync` does not flush the drive cache, and neither engine uses `F_FULLFSYNC` by default [VC: Apple and SQLite documentation]. The contract is therefore enforced by configuration, and the crash claim stays limited to process crashes.

WAL size before and after each checkpoint, the checkpoint's outcome and elapsed time, and the WAL size at every phase boundary are recorded for both engines. A peak observed only during a phase is not sampled, and this is stated in the results.

In the uncounted S smoke run, SQLite's WAL reached 2.7 GB during the 20 s D2 window, with continuous readers holding back checkpoints, and the managed checkpoint truncated it to 0. PostgreSQL's `pg_wal` held 453 MB. This supports the WAL explanation of the extra 3.1 GB on SQLite at L [V: `results-e3/smoke-S/raw/S-*.json`, `checkpoint_after_p5`; not counted].

**Excluded, with reasons:**
- **Plain `sqlite-delta` and `pg-delta`.** Their SQL graph numbers from the original run stand.
- **A server-PostgreSQL arm.** It is the same binary and the same SQL. Hosted performance depends on Linux, hardware and network, which this Mac cannot stand in for. Migration cost is measured as code and data (N6).
- **Flat manifests and graph databases.** Already decided.
- **Sentry.** Cal.com supplies real structure, within the cap.

## 4. Fixes, each with the test that proves it

The tests run with `storage-bench e3 selftest --size S --pg` and write `results-e3/selftest/selftest.json`.

**Negative controls.** Every test also runs against the original behaviour, reproduced through:
- `Legacy` switches in `src/backends/projected.rs`, which keep the original code paths;
- the original estimate and the original retry loop;
- `postgresql_embedded`'s own lifecycle;
- the original flat-manifest reader.

A row is **valid** only if the test passes on the fixed code and, where an original counterpart exists, fails on it **for the named reason**. The reason is asserted on the control's output, and an error in a control counts against the row. Four rows have no original counterpart and only need to pass: the oracle check, socket-only operation, and the two P7 smoke runs. Revision 5 has 25 rows; see section 12 for the result.

The projection logic is engine-independent, so the projection tests run on SQLite. PostgreSQL is covered by the lifecycle tests and by the P7 smoke run on both engines.

| # | Fix | Test (negative control) |
|---|---|---|
| F1, F2, F6 | The projection serves a named ref per repository. It advances only when that ref moves, by the difference between the served head and the new head, so merges are incremental. Every update emits one event bound to its old and new head and to the projection's build generation; a full build changes the generation. Commits carry `ref_name`. | A feature commit leaves the served head alone. A merge advances it with exactly one event: removed and added counts equal to the reference's, and an unchanged generation. The projection equals a fresh build at the tracker's heads. Post-merge graph reads are correct and come from the projection. An off-branch merge leaves the head alone. *Original (the whole old path: parent-based selection, delta from the parent, overwritten statistics, no events): the feature commit takes over the served snapshot (asserted).* |
| G1 oracle | The harness tracks every ref head itself. Rebuild checks compare edges (claim, key, endpoints, status), node flags, Q5 pairs and the validity of every Q5 witness path against a fresh build at those heads, never at the projection's own snapshot. | A skipped update is detected. So is a full rebuild that reports a plausible event (right heads, right sizes, old generation), through the generation change. (This test checks the oracle itself, so it has no original counterpart.) |
| F3 | Every graph read (Q1 paths, Q1 reach, Q2 edge-diff side, Q4, Q5, Q6) chooses its snapshot, checks freshness and reads under one guard. A read with an empty snapshot takes the latest served heads under that same guard and records them. | A ref move is forced between the check and the read for **all six** kinds. Each kind uses an input whose projection step differs between the two snapshots. The result must equal the reference for the requested snapshot. *Original: every kind returns a wrong answer, not an error (asserted).* |
| F4 | Delta-added endpoints carry their entity rows, fetched from the record store; host and category flags and the category list are kept. | Production path: new category, function and host entities, then a commit whose claims connect them. The projection must equal a fresh build and find the new leak. *Original (no entity rows): the leak is missing (asserted).* |
| F5 | The second-process reader opens the configured manifest, and a failed ref lookup is an error. A PostgreSQL second-process reader is added. | On a delta store, every sampled answer equals the reference, there are no errors, and `step` is read back. *Original (flat): Q3 answers empty (asserted).* |
| F7 | A rebuild-equality check after P1, after each W2 pool, after D2, after D3, in the CLI observer and after crash recovery. | Covered by F1 and the G1 oracle test. |
| F8 | D2 and D3 writer chains are long enough (D2: 1,500 commits). Readers and writers start together at a ready barrier. Readers use the latest served head. Projection hits are counted per reader handle. The second-process reader runs through the idle baseline and the write window, and must produce a RESULT, overlap both windows, and have no errors. Its correctness samples have separate budgets: up to 60 write-window and 20 idle answers. In-process readers count only write-window samples. G1 needs at least 20 verified write-window graph answers in each process class, so zero is a failure, and every verified answer must be correct. `p5_d2.failed` feeds G1. | D2 must be valid: chain not exhausted, window covered, minimum samples per reader, projection hit share ≥ 0.99, no wrong sampled result. *Original: a short chain is exhausted; a snapshot fixed before the phase falls back to SQL (both asserted).* |
| F9 | A PostgreSQL lifecycle we own (`src/backends/lifecycle.rs`): <ul><li>data under `~/Library/Application Support/appintel-e3/`, mode 0700;</li><li>a Unix socket in a 0700 directory under `$TMPDIR`, with `listen_addresses=''`, `peer` for local connections and `reject` for host;</li><li>start or reuse under an exclusive lock;</li><li>identity checked (system identifier and data directory);</li><li>stale-PID detection;</li><li>no stop on `Drop`; an explicit `stop` that stops only a live postmaster of this directory, after the identity check, and verifies the stop;</li><li>`stop` with no live server reports success only after the identity check; `destroy` checks identity before deleting and refuses when the stop fails;</li><li>a planted data directory refused, untouched.</li></ul> | (i) Concurrent start: one starts, one reuses. *Original (lock removed): one fails.* (ii) A exits while B is mid-query: B is unaffected. *Original, `postgresql_embedded`: dropping the server breaks B's query.* (iii) Dead PID, and a PID reused by another process: recovered. *Original `pg_ctl`: refuses the reused PID.* (iv) Planted directory: refused, unmodified. *Original: `postgresql_embedded` accepts and runs it (one `refused` field for both).* (iv-b) Cleanup: `destroy` refuses a planted directory and leaves it intact. *Original destroy: deletes it.* (v) On this cluster: no TCP listener of its postmaster (`lsof`), `pg_hba` only `local peer` and `host reject`, and a connection as another role over the socket is refused (no original counterpart). |
| F10 | SQLite settings applied and read back on every connection; WAL reported separately; a managed `TRUNCATE` checkpoint. | `synchronous=2`, `temp_store=2` and `journal_size_limit` on the main and a second connection; the WAL is 0 bytes after the checkpoint. *Original settings: fail.* |
| F11 | Cold start is measured from process spawn to the first answer. | An injected 700 ms server-start delay shows up in the measurement. *Original (timed from after open): it does not.* |
| F12 | Projection memory: a counting global allocator; the corrected `est_bytes` (16-byte `(i64, u32)` entries, hashbrown buckets). | In an isolated process at M, a 10 MiB probe reads back exactly. The estimate is within 2% of the live bytes after the build and after 10 updates. *Original estimate: −9.2%.* |
| F13 | Output only under `--out` (default `results-e3/`); the summary is built from it alone. `BENCH_ROOT` points a run at a copy of the benchmark root. | Run against a **copy** of the root whose `results/` is read-only (the original tree is never touched), with a deliberate Q3 mismatch injected. The run exits with the failed-gate status, the mismatch is recorded in the output, and the copy's `results/` (ignored `raw/` included) is unchanged. The E3 summary step is checked the same way: it writes only `<out>/summary.md`. *Original harness and summary: fail with permission denied on `results/` (asserted).* |
| Retry | Only transient pre-commit errors are retried (SQLite busy or locked; PostgreSQL serialization failure or deadlock), under one 30 s deadline, after checking by commit id that nothing was committed. A failure after the commit is returned, never retried. A failed presence lookup is **uncertain**, and is never replayed. | An injected failure after the commit, fatal and **transient**, is reported once, with the commit whole by content. *Original loop: replays the committed write (duplicate key, asserted).* |
| Crash oracle | See P8. | An acknowledgement sent before the commit, with a kill inside the transaction, is detected as a lost acknowledged write. |
| Timing | Every call is timed through result materialisation. Hashing and reference checks happen after the timer everywhere: P2, the D2 readers including the second process, P7, P8 recovery and P9 (children report their own answer time, taken before hashing). A call over 120 s fails its cell, and an incomplete cell fails its gate. Raw samples are kept unrounded. | Reviewed at R1 in `src/e3/mod.rs` (`cell`, `call_raw`, `stats_raw`) and `src/e3/child.rs`. |

**Not fixed, because they cannot change the decision:** the per-frame allocations in the traversals (the same code serves both candidates), and the plan variance of PostgreSQL's Q2.

## 5. Workloads, datasets and fixtures

**Datasets:**
- **L synthetic**, seed 42.
- **Cal.com real**, from `data/real/cal.com/`, with the BLAKE3 hashes of all four files and the harness commit (with a dirty flag) recorded in every output file's `env.provenance`.
- **S**, for the self-test and smoke runs only; never counted.

The generator's pools before D2 are unchanged from the original run. E3 adds, after everything else (`gen::GenOpts`):
- a D2 chain of 1,500 commits;
- D3 chains of 400 commits per writer, only with `--d3`;
- 86 median-sized CLI commits;
- 8 CLI stress commits (1% of files);
- a pair of `main` commits with the same parent;
- a 150-commit crash chain.

**Fixture.** `e3 fixture` builds the store after P1 (W1, the history, refs), checkpoints it and stops it. Every process test starts from an APFS clone of it (`cp -c`), restored fresh for each block, trial or test.

| Phase | Content (L and Cal.com unless stated) |
|---|---|
| P1 | W1 and the history replay (per-commit timing by size bucket); refs written; the projection served on `main`. |
| P2 | Timed reads at the served heads, 5 warm-up and 30 registered calls cycling the inputs: Q1 paths at 6 and 12 hops, Q1 reach at 12, Q3, Q4, Q5, Q6 neighbourhood, Q7, Q2 edge diff (branch heads, built on demand), Q6 export (reported only). Every call is checked against the reference; every graph call must hit the projection. **Declared not applicable before the runs:** the Q2 branch-head cell on Cal.com, whose history has no branch-head pair. The raw file records it as `not_applicable`. Any other registered cell that cannot be produced fails G1. |
| P3 | The W2 pools (1% main, 10% main, 1% branch, merges) with ref compare-and-swap. The event binding and delta-size oracle runs on every commit; rebuild equality runs after each pool. |
| P4 | Post-W2 correctness of every graph read and Q3 at the tracker's heads. |
| P5 | D2: a 10 s idle baseline, then a 20 s window. One writer on `main`, 4 in-process readers at the latest served head, and 1 second-process reader (SQL, configured manifest, latest `main` from the refs table). Same op mix: Q3, Q1 paths at 6 hops, Q6 neighbourhood. |
| P6 | D3 (cut first): k ∈ {1, 2, 4, 8}, a 20 s window per k, writers on their own refs forked from `snap_after_w2`, 8 readers at the latest served `main`. Samples below 200 per reader flag the window as underpowered; this never disqualifies a candidate. |
| P7 (L) | CLI-shaped test, described below. |
| P8 (L) | Crash test, described below. |
| P9 (L) | Cold start: 20 fresh processes per cell, timed from spawn to `ANSWER`. Cells: Q3 and Q1 at 6 hops (which builds the projection); for PostgreSQL, with the server stopped (gated) and already running (information). The idle server's RSS and CPU over 10 s are recorded. |
| P10 | Install, described below. |
| P11 (L) | Migration, described below. |

**P7, the CLI-shaped test.** N ∈ {1, 4, 8} processes per round, 6 rounds per N: 6 × 13 = 78 write and 78 query-only processes per candidate in each of 3 runs.
- Each block of rounds starts from a fresh fixture clone, and the oracle is reset with it.
- A write process opens the store (PostgreSQL: start or reuse), commits one median-sized change to its own branch through a ref compare-and-swap, answers Q6 neighbourhood in SQL (a fresh CLI builds no projection), and exits. Its reported head must equal the oracle's head for that commit, and its Q6 must equal the reference there.
- A query-only process then answers Q3 and Q6 at the head the oracle wrote (never the head a child reported). Both are checked.
- **Server classes (PostgreSQL).** Round 0 of each N is the first invocation after a stop: the server is stopped before the write phase **and again before the query phase**, and exactly one process in each phase must report `started`. Rounds 1–5 run with the server retained after exit, and no process may start it.
- Recorded per process: spawn-to-main, spawn-to-ready, go-to-answer, and user-visible time (spawn-to-main plus go-to-answer). Children report `READY` and are released together with `GO` on stdin.
- Also run, each on a fresh clone:
  - one same-ref conflict: two processes advance `main` from the same parent; the winner must be whole by content and the loser absent;
  - one already-open reader with a projection that follows another process's commit (`sync_refs`) and answers from the projection at the new head;
  - the 1% stress round (N = 8), reported only.

**P8, the crash test.** A 3,000-commit chain on `main`.
- **Calibration.** Each run first kills a writer 1.5 s after its first ACK and counts the commits written. The chain must be at least 2× that count, or the run is invalid (S3). A kill after the chain ends is therefore invalid by construction, never a pass.
- Trials:
  - SQLite: 2 deterministic + 10 seeded random trials.
  - PostgreSQL: the same 12 for each of kill-CLI-only, kill-postmaster and kill-both, 36 trials.
- Each trial starts from a fresh fixture clone.
- **Journal.** The writer reports `READY`, is released, prints `SUBMIT <id>` before each write and `ACK <id>` after it returns. The parent drains every line after the kill.
- **Kill points:**
  - inside the transaction (`INTX`, before `COMMIT`);
  - after the commit and before the acknowledgement;
  - random, uniformly 0–1.5 s after the first acknowledgement.
- **Kill-postmaster does not kill the writer.** A paused writer is resumed and must notice the dead server itself. If the harness has to kill a hung writer on its 60 s timeout, the trial **fails**.
- **Signal delivery** is checked: each killed process must be gone within 5 s.
- **Validity.** A random kill that lands after the whole chain was written makes the trial invalid (S3).
- **Oracle, by content and full row sets.** Every row a write touches is read back and compared with the submitted payload. Each table's **full** row set selected by the commit's own ids (links, requirement associations and status history by the commit's own claims) must equal the payload's, so unexpected extra rows fail. Commits never submitted are checked absent in every table, by the commit id and by the commit's own claims, so an orphan row is found. Tables compared: commit, parents, run, LLM calls, blobs (content hash), unit versions, claims (all columns), evidence (all columns), claim links, requirement associations, status history, manifest rows.
  - Every acknowledged commit must be whole.
  - A commit never submitted must be absent.
  - A submitted, unacknowledged commit must be whole or absent, never partial.
  - No commit may be whole after an absent one.
  - Each whole commit's resolved manifest must equal the reference.
  - The `main` ref must equal the last whole commit.
- **Post-recovery projection check.** A projection is built at the journal's head, must equal a fresh build, and its Q1 paths and Q5 (witness paths included) must equal the reference.
- **Integrity:** SQLite `PRAGMA integrity_check`; PostgreSQL `pg_amcheck --heapallindexed`.
- **Recovery time:** a fresh process, from spawn to the first Q3 answer time.
- **Raw evidence per trial:** submitted and acknowledged counts, the state of every submitted or present commit, signals, writer exit, recovery, projection check, integrity output and problems.

**P9, cold start.** 20 fresh processes per cell, in each of 3 runs. Time runs from spawn to the child's answer time, taken before hashing. Any single call over 120 s fails its cell. Cells: Q3, and Q1 at 6 hops (which builds the projection). For PostgreSQL, each cell runs with the server stopped (every run must report `started`) and with it running (every run must report `reused`). The idle server's RSS and CPU over 10 s are recorded.

**P10, install (3 runs per candidate; `--install-runs` sets the count, 1 per near-threshold rerun).**
- **PostgreSQL:** each run starts from an empty directory.
  - Download the pinned archive (`postgresql-17.12.0-aarch64-apple-darwin.tar.gz` from theseus-rs `postgresql-binaries` 17.12.0; 90,196,480 bytes compressed [V: release listing]).
  - Check the SHA-256 of the bytes received against the release's published `.sha256`.
  - Extract, then initialise, start and query through the candidate's own lifecycle (socket, peer).
  - Recorded: compressed bytes, extracted bytes, first-run seconds (download to the first answered query; the timer stops before any cleanup, as for SQLite), and `codesign`, `spctl` and `xattr` output on the extracted `postgres`.
- **SQLite:** a fresh store created, given its schema and queried by the CLI itself.
  - The release-binary size increment of bundled SQLite is measured by building a minimal crate (`e3-size/`) with and without the `sqlite` feature.

**P11, migration.** A bounded fixture transfer (`e3 migrate`): the SQLite fixture is copied table by table into a new managed PostgreSQL cluster through the existing schema. Checks:
- an order-independent content digest of **every table**, which covers every ref by value, every blob, status history and evidence;
- every history commit whole;
- claim statuses;
- Q1, Q5 (witness paths validated) and Q3 at the history heads **and at every Q2 endpoint**, plus the Q2 edge and flow diffs, Q6, Q7, Q8 runs and the sampled blobs.

The output records the harness provenance. If it does not fit the cap, its cost is reported as unknown.

## 6. Repetitions, statistics and the gate map

**Blocks.**
- Three independent paired blocks per dataset for P1 to P5.
- Each block runs both candidates in fresh processes, on fresh stores, with seed 42, phases in fixed order.
- Candidate order alternates A B, B A, A B.
- P7 to P9 run once per candidate at L; their repetitions are internal (rounds, trials, runs).

**Statistics.**
- Quantiles use the nearest rank. The p95 of 30 calls is the 29th value; the p95 of 20 cold starts is the 19th; the "p95" of a one-sample class is that sample.
- A gated statistic is the **median over blocks of the per-block value**. P7, P9 and P10 run 3 times; their statistic is the median of the per-run value.
- **Near-threshold rule:** if any block's or run's value is within ±10% of its limit, that candidate and dataset gets 2 extra blocks or runs, once. They are numbered `rep3` and `rep4`, or `run3` and `run4`, so every file keeps its own name. The median is then taken over all of them.
- **Errors** in a gated cell make it fail; they are never missing samples. A single call over 120 s fails its cell.
- **Incomplete:** a cell with fewer than its registered samples, or with zero calls, is incomplete, and **an incomplete cell fails its gate**.
- **Process exit.** Every action exits with status 3 and `ok: false` when any gate or validity check in its output fails.

| Gate | Operation and inputs | Phase, process class | Statistic | Raw field |
|---|---|---|---|---|
| G1 correctness | Every P2 to P5 check | in-process; second process; CLI observer | all pass | `raw/*.json`: `g1_pass`, `failures`, `p2_reads.*.{mismatches,hit_violations,errors}`, `p5_d2.validity.sampled_results_wrong` |
| G2 CLI | P7 write and query processes, conflict, observer | separate processes | no failure | `cli/*.json`: `g2_pass`, `failures` |
| G3 crash | Every P8 trial | separate processes | no failure | `crash/*.json`: `g3_pass` |
| G4 Q1 paths 6 | `Op::Q1Paths(c, 6)`, all query categories | P2, in-process | p95 ≤ 100 ms | `p2_reads.q1_paths_6.p95_s` |
| G4 Q1 paths 12 | `Op::Q1Paths(c, 12)` | P2 | p95 ≤ 500 ms | `p2_reads.q1_paths_12.p95_s` |
| G4 Q3 / Q4 / Q6 | requirements / paths / entities (**Q6 = neighbourhood**; export is information only) | P2 | p95 ≤ 100 ms each | `p2_reads.{q3_requirement,q4_affected,q6_neighbourhood}.p95_s` |
| G4 Q5 | `Op::Q5` | P2 | p50 ≤ 10 s | `p2_reads.q5_any_leak.p50_s` |
| G4 staleness | every P3 served-ref update event | P3 | p95 ≤ 50 ms | `p3_update_events[*].staleness_s` |
| G4 small commit | history commits changing ≤ 2 files | P1 | p95 ≤ 100 ms | `p1.history.by_files_changed["files<=2"].p95_s` |
| G4 D2 reader | in-process reader calls started during the write window | P5 | p95 ≤ 1 s | `p5_d2.during_writes.p95_s` |
| G4 cold start | Q1 at 6 hops; PostgreSQL with the server stopped (gated); server running is information only | P9 (L), 3 runs | median of the per-run p95 of 20 ≤ 2 s | `coldstart/*.json`: `cells["server_stopped/q1"]` or `["no_server/q1"]` |
| G4 CLI | user-visible time of write and of query processes, separately for the first invocation after stop and for retained invocations | P7 (L), 3 runs | median of per-run p95 (first-after-stop: per-run maximum) ≤ 1 s at N = 1, ≤ 5 s at N = 8 | `cli/*.json`: `blocks[*].{write,query}[*].user_visible_s` |
| G5 install | P10 | normal user | starts with no manual step and no Gatekeeper block | `install/*.json` |

A P5 window that fails its validity assertions (`valid: false`: exhausted chain, window not covered, too few samples, or hit share below 0.99) is a benchmark defect (S3), not a candidate failure.

## 7. Scorecard (exhaustive, fixed before any run)

Each criterion is scored **per outcome** as 0, 1 or 2. Gates decide eligibility and **never score**: a candidate gets no points for passing a gate. Only mitigations present and tested in the reviewed code count. Every score cites a raw field.

Score = Σ(weight × score) / 2, out of 100.

| Criterion (weight) | 2 | 1 | 0 | Boundary examples |
|---|---|---|---|---|
| N1 Installation (15) | No download beyond the CLI itself, and a binary increment ≤ 10 MB | A one-time automated download ≤ 300 MB compressed, a first run ≤ 60 s (median of the 3 P10 runs), and works offline afterwards | Anything else: a manual step, > 300 MB, > 60 s, or network needed after the first run | 300 MB, 40 s → 1. 301 MB, 40 s → 0. 12 MB increment, no download → 1. |
| N2 Supply chain (15) | All binaries built from source by our build (crate sources checksummed in `Cargo.lock`), or vendor-signed and notarised | Third-party binaries verified against a SHA-256 pinned in our source, independent of the download origin, **implemented and tested in the reviewed code** | Anything else | A pin recorded in a document but not enforced → 0. |
| N3 Lifecycle responsibilities (15) | None of R1–R7 is needed | Every needed R1–R7 is implemented and passes its F9 test | Any needed responsibility untested or failing | Line counts are reported but not scored. |
| N4 Recovery magnitude (20) | p95 recovery ≤ 2 s over all P8 trials pooled | ≤ 10 s | > 10 s | 2.00 s → 2; 2.01 s → 1; 10.0 s → 1. |
| N5 Recurring maintenance tasks (10) | 0 tasks among T1–T4 | 1 task | ≥ 2 tasks | — |
| N6 Migration to hosted (15) | One dialect and one adapter in every mode | Two adapters; the P11 transfer is verified; and the contract checks pass on both engines | Two adapters, and the transfer is unverified, unknown or failing | The dialect share is published for information and is not thresholded. It enters N5 as T2. |
| N7 Local performance (10) | Every G4 cell and Q7 within half its limit (Q7 reference: p95 ≤ 500 ms), and no material deficit | Every G4 cell met, and at most one material deficit | Two or more material deficits | — |

**N7 cells:** the G4 latency cells (P2, P1 small commit, P3 staleness, P5 D2 reader, P7 CLI per N and class, P9 cold start with the server stopped) and Q7. P9 cells with the server running are information only. Comparisons are matched:
- PostgreSQL's first-after-stop P7 class (round 0) is compared with SQLite's round 0, and its retained class (rounds 1–5) with SQLite's rounds 1–5, for each N.
- P9 PostgreSQL server-stopped is compared with SQLite's no-server cell.

**Material deficit:** a cell where the candidate's statistic (as in section 6) is at least 2× the other's, and the min–max ranges over blocks or runs do not overlap. Q7 is included because it was the largest engine difference.

**Responsibilities R1–R7** (defined before counting):
- R1: install and locate the binaries.
- R2: initdb and configuration.
- R3: start or reuse under a lock.
- R4: stale-PID and crash recovery.
- R5: identity check and planted-directory refusal.
- R6: socket directory and permissions.
- R7: stop and retention policy.

**Recurring tasks T1–T4:**
- T1: major-version upgrades of users' local data directories (`pg_upgrade` or dump and restore [VC: PostgreSQL documentation]; SQLite's file format is stable [VC: sqlite.org]).
- T2: a second SQL dialect kept in step with the first (the measured dialect-specific share is published).
- T3: binaries distributed outside Cargo that we must track for security releases.
- T4: lifecycle code that we maintain.

Hosted operations common to both outcomes (server provisioning, backups) are excluded.

**The frozen dialect measurement** is `prototypes/storage-bench/e3-dialect-diff.py` (normaliser and operation map). Today: 12 of 21 `Store` operations need dialect-specific SQL or engine-specific Rust. 13 of 40 SQL files differ after normalisation, and 33 differ raw [V: script output, 2026-12-10].

**Missing evidence (no redistribution).** Let L be the raw lead of (a) over (b) on the scored criteria, on the 0–100 scale **without renormalisation**, and M the sum of the weights of every criterion that cannot be scored for both outcomes. A missing criterion can move the lead by at most its weight, so the true lead lies in [L − M, L + M].

The case in section 8 is decided only if it is the same at both ends of that interval:
- both ends ≥ 10: a clear lead for (a);
- both ends ≤ −10: a clear lead for (b);
- both ends strictly inside (−10, 10): a measured tie.

If the interval crosses either ±10 boundary, the result is **incomplete evidence**. No weight is redistributed.

**Sensitivity.** Each weight in turn is moved by ±5, and the others are rescaled to keep 100.

## 8. Outcomes, set in advance

| Case | Rule | What E3 reports |
|---|---|---|
| Candidate failure | Exactly one candidate fails a gate, for a real engine or lifecycle property (not a benchmark defect, S3). | The other outcome, if that candidate is eligible. |
| Neither eligible | Both fail gates. | No recommendation. Stop. |
| Clear result | Both eligible, evidence complete, margin ≥ 10 points, and the leader stays the leader under every sensitivity shift. | The leader, with the margins. |
| Preference-sensitive | Both eligible, evidence complete, margin ≥ 10, but some ±5 shift flips the leader. | The leader, flagged as preference-sensitive, with every margin. The owner decides. |
| Measured tie | Both eligible, evidence complete, margin < 10. | (b), one SQL dialect, flagged as a tie. The owner's stated preference (map #1: "avoiding a costly migration outweigh[s] simplicity") applies **only** here. |
| Incomplete evidence | A gate cell or scored criterion is missing, and redistribution cannot rule it out. | Incomplete, naming the missing cells. It is never resolved to PostgreSQL by default. |

## 9. Review checkpoints

Codex, a different model family on subscription, performs the reviews. If Codex cannot do one, a fresh Claude agent that did not write the code does it.

- **R0, protocol approval.** The owner has delegated it to the architect, together with a Codex review of this protocol. The file is then frozen.
- **R1, code review of the fixes, before any counted run.** The reviewer reads the diff against `cc1cd87`, this protocol and the audit list. For each row of section 4, the reviewer confirms the fix, confirms that the test fails on the original (`selftest.json`: `passes_on_original = false`), and re-runs `e3 selftest --size S --pg`. Output: `results-e3/review/R1-code-review.md`. Runs made before sign-off are discarded.
- **R2, raw-results verification.** The reviewer recomputes every number in the write-up from the unrounded samples, checks every validity assertion and the unchanged `results/` tree, and confirms that each conclusion cites a raw field. Output: `results-e3/review/R2-results-verification.md`. Any discrepancy blocks the write-up.

### R1 acceptance and recorded limitations (2026-12-10)

R1 was accepted by the architect, under the owner's delegated R0, after Codex reviews e3r1, e3r1b and e3r1c and a self-test with all 25 rows valid.

The final round added three controls:
- verifiable kinds are filtered before the D2 write-window budget;
- orphan rows of never-submitted commits are found;
- P9 failures are judged per cell.

Recorded limitations:
- **Crash margin at L.** Whether the 3,000-commit chain covers the 1.5 s random window with a 2× margin at L is measured only in the counted run. A shortfall makes the run invalid (S3).
- **Cal.com Q2.** The branch-head Q2 cell is not applicable on Cal.com (section 5).
- **D2 Q3.** Q3 answers from D2 readers are not verified: they depend on concurrent writes. Only the snapshot-only Q1 and Q6 answers are verified.
- **F13.** The assertion on the original behaviour accepts permission denied from either original command, the harness or the summary; in the self-test both produced it.

## 10. Time-box and stopping conditions

**Cap.** 3 working days in total, including the fixes already made. The counted matrix, estimated from the S smoke run (section 12), must fit in one working day of machine time, or it is cut in reverse priority order.

**Priority order, cut from the bottom:**
1. R1.
2. Fixtures and P7, P8, P9 at L.
3. P1–P5 at L, 3 blocks.
4. P1–P5 at Cal.com, 3 blocks.
5. P10 and P11.
6. The `[normal]` information arm.
7. D3.

| Condition | Action |
|---|---|
| S1: a candidate fails a gate for a real property | Stop measuring it; finish only the other's gates. |
| S2: the outcome cannot change | Stop, but only after every mandatory gate for every eligible candidate, Cal.com included, is complete. |
| S3: a benchmark defect | Stop. Fix it, get R1 on that fix, and move the affected runs to `discarded/` with the reason. |
| S4: the cap is reached | Stop. Report **incomplete evidence** with the missing cells. Never default to an outcome. |

There is no tuning beyond section 3 and no new research phase.

## 11. Threats to validity

- **One Mac, warm OS cache.** Purging it needs sudo.
- **Process crashes only.** The OS-crash half of the contract is enforced by configuration, not tested (section 3).
- **Partly synthetic data.** Content is synthetic. Cal.com supplies structure and history only.
- **Process placement.** SQLite runs inside the harness process; PostgreSQL pays IPC. The CLI test measures both as real processes.
- **The counting allocator.** It adds one relaxed atomic per allocation to both candidates equally [A: negligible].
- **Judgement.** The thresholds and N1/N2 categories are judgement [P]. R0 exposes them before the runs.
- **The implementer runs the benchmark.** R1 and R2 mitigate this.
- **The lifecycle manager is prototype code.** It understates production cost [A]; T4 records that cost as a recurring task.
- **Known facts.** Several scores are largely knowable before the runs (N2, N3, N5 and N6 follow from the design). The weights were fixed by the owner before this was spelled out; R0 should confirm them knowing it.

## 12. Outputs, smoke estimate and cost

Everything goes under `prototypes/storage-bench/results-e3/`, never under `results/`:

```
results-e3/
  protocol-commit.txt   env + dataset SHA-256 inside each raw file
  selftest/selftest.json             fix tests with negative controls
  smoke-S/                           not counted
  raw/<dataset>-<cand>-<sync>-rep<k>.json   P1–P6, unrounded samples
  cli/ crash/ coldstart/ install/ migrate/  P7–P11
  discarded/ (each with a reason)    review/R1-code-review.md  review/R2-results-verification.md
  summary.md                         generated from results-e3/ only
```

**Self-test (revision 5).** `results-e3/selftest/selftest.json`: all 25 rows are valid. Each control fails for its named reason, and none errors [V: self-test output, 2026-12-10].

**Smoke estimate.** Per-action wall times at S are in `results-e3/smoke-S/timing.txt`. The counted matrix is estimated at about 3.2 h of machine time, or 4.5 h worst case, in `results-e3/smoke-S/estimate.md`.

In the S smoke, every action exits 0 on both engines:
- D2 verified 160 in-process and about 40 external write-window answers per engine.
- The crash calibration margins were 2.7× (SQLite) and 3.1× (PostgreSQL), and every crash trial is valid.

**Measured during the smoke (not counted):**
- PostgreSQL archive: 90,196,480 bytes compressed and 264,602,715 bytes extracted. The SHA-256 of the received bytes matches the published one. The first run takes 4–5 s.
- The `postgres` binary is ad-hoc signed and `spctl` rejects it. It runs because a `curl` download carries no quarantine attribute.
- Bundled SQLite adds 1,846,832 bytes to a release binary.
- The S fixture transfer verifies every table's content.

**Cost: $0.** No API calls. Reviews run on subscription CLIs (decision 0012). The PostgreSQL archive downloads (P10) come from GitHub.

## Stopped (2026-12-10, decision 0015)

[Decision 0015](../decisions/0015-provisional-stack-and-build-first.md) stopped E3 after valid counted runs at size L and on Cal.com. The L migration transferred the store in 11.6 s with 19 identical table digests and passed 54 of 464 read-equivalence checks before it stopped. The SQLite NORMAL information run did not run.

Both candidates passed every gate. The scorecard favoured SQLite WAL with `synchronous=FULL` (70 to 40), with SQLite N6 missing. PostgreSQL led on local performance. See the [raw runs](../../prototypes/storage-bench/results-e3/raw/), [matrix log](../../prototypes/storage-bench/results-e3/matrix.log) and [scorecard](../../prototypes/storage-bench/results-e3/analysis.json) generated by [e3-analyze.py](../../prototypes/storage-bench/e3-analyze.py). No R2 or R3 review was done.
