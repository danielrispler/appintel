# Storage benchmark: results and recommendation

Status: accepted as the evidence for the storage decision (`../decisions/0001-storage-postgresql-with-in-memory-graph-projection.md`). Date: 2026-12-09. Prototype ticket: "Storage measurement prototype: five candidates on the defined workloads" (#41).

Marks: **[M]** measured (result file named), **[V]** verified by reading source or output, **[A]** assumption or inference, **[P]** proposal. Nothing here is a decision.

## 1. Question

Which storage architecture should hold the Application Knowledge Model, judged by measurement on the workloads defined in `../research/technical/storage-architecture-comparison.md` (Q1 to Q8, W1 to W4, D1 to D3)? The user's preferred direction going in: a relational system of record (leaning PostgreSQL), plus a rebuildable graph projection only if measurements justify one, and never two authoritative databases.

## 2. What was run

Code, design and raw notes: `prototypes/storage-bench/` (`DESIGN.md`, `NOTES.md`, `results/`). The final results are the `*-final*.json` files and `results/summary.md`. Development runs are kept under `results/dev/` and are not used here.

**Candidates** (eight; the user's five plus three variants):

| Id | Record store | Graph queries | Version storage |
|---|---|---|---|
| `sqlite` | SQLite 3 (`rusqlite`, bundled) | recursive SQL | flat manifest |
| `sqlite-delta` | SQLite | recursive SQL | checkpoint + delta |
| `sqlite+petgraph` | SQLite | in-process petgraph projection | flat manifest |
| `pg` | PostgreSQL 17.12 (`postgresql_embedded`, child process) | recursive SQL | flat manifest |
| `pg-delta` | PostgreSQL | recursive SQL | checkpoint + delta |
| `pg+petgraph` | PostgreSQL | in-process petgraph projection | flat manifest |
| `pg+ladybug` | PostgreSQL | LadybugDB 0.23.1 projection (embedded, `lbug`) | flat manifest |
| `pg+neo4j` | PostgreSQL | Neo4j Community 5.26.35 projection (server, Bolt via `neo4rs` 0.9.0-rc.11) | flat manifest |

A projection holds one snapshot's relation graph, is built from the record store, is updated incrementally after each commit, and is never written directly. Evidence is always fetched from the record store. [V: `prototypes/storage-bench/src/backends/projected.rs`]

**Versioning model.** Each claim belongs to an immutable unit version (a file's or a derived flow's analysis). A commit is a manifest of unit versions, as Git does for trees, so branches and merges need no special case. Two storage forms were measured: a *flat* manifest (every unit for every commit) and *checkpoint + delta* (a full manifest every 64 first-parent commits, otherwise the change against the first parent). [V: `DESIGN.md`, `NOTES.md` item 2]

**Datasets.** Synthetic S, M, L, calibrated against five real repositories (`../research/technical/real-repository-scale-measurements.md`): relation claims at one snapshot 12k / 105k / 657k; about 1,000 commits of history with heavy-tailed churn (median 2 files per commit) and 2 to 3% merges. Real data R: the Graphify code graph and the real last-2,000-commit history of Cal.com (106k relations) and Sentry (655k relations), with synthetic data categories, claims and evidence on top. On R, edges are code structure, not data flows. [M: dataset lines in `results/summary.md`]

**Fairness rules.** Every candidate gets the same rows in the same order, and the same indexes on both SQL engines. Durability is on. Each read is measured 30 times after 5 warm-up calls, or fewer when one call exceeds 1 s (flagged `n=k`). Candidates run one after another on an otherwise idle machine: Apple M5, 10 cores, 32 GB RAM, macOS. **Correctness comes first.** Every read result of every candidate is compared with a plain-Rust reference implementation. A candidate with any mismatch has its timings withheld. Deliberate breaks were shown to be caught, for every engine. [V: `NOTES.md`]

## 3. Correctness

Every candidate that ran passed every check (186 to 463 checks per candidate per dataset) at S, M, L and Cal.com, and `sqlite` on Sentry. The only failure was `pg+ladybug` at L. On Sentry, the other candidates were stopped before running (section 9). [M: `results/*-final*.json`, `correctness`]

`pg+ladybug` at L did not finish. An unbounded reachability query failed with "Buffer manager exception: Unable to allocate memory! The buffer pool is full". The buffer pool had been set to 1 GiB. A re-run with a larger pool is in section 9. [M: `results/raw/final-L.log`]

Engine defects found on the way:

- **LadybugDB 0.23.1, `ACYCLIC` path mode**, returned paths that repeat an interior node. Explicit node checks were added to get correct answers. [V: `NOTES.md`, `## pg+ladybug`]
- **Neo4j `ANY SHORTEST`** took about 28 s for one category at S. Reachability was rewritten as `RETURN DISTINCT` variable-length patterns. [V: `NOTES.md`, `## pg+neo4j`]
- **petgraph's `all_simple_paths`** cannot filter by status and merges parallel edges, so the traversals are hand-written. [V: `NOTES.md`]

## 4. Results

p50 in milliseconds unless marked. Full tables with p95: `prototypes/storage-bench/results/summary.md`.

### 4.1 Graph workloads: where a projection pays

| Workload, size L (657k relations) | sqlite (best SQL) | pg (best SQL) | pg+petgraph | pg+neo4j | pg+ladybug |
|---|---|---|---|---|---|
| Q1 all simple paths, 12 hops (15k paths) | 558 | 981 | **23** | 1,836 | failed |
| Q1 reachability, 12 hops | 169 | 477 | **1.0** | 10 | failed |
| Q5 every category reaching every host, unbounded | 72,695 | 317,058 | **3,660** | 408,068 | failed |
| Q4 impact of a changed file | 48 | 36 | **12.5** | 21 | failed |
| Q6 two-hop neighbourhood | 120 | 5.1 | **1.8** | 2.2 | failed |
| Q2 edge diff, two commits (projection built on demand) | 3,350 | 3,678 | **416** | 76,756 | failed |

| Same workloads, size M (105k relations) | sqlite | pg | pg+petgraph | pg+neo4j | pg+ladybug |
|---|---|---|---|---|---|
| Q1 paths, 12 hops | 171 | 316 | **12** | 1,089 | 115 |
| Q5 unbounded | 3,614 | 18,835 | **149** | 6,574 | 1,283 |
| Q2 edge diff (branch heads) | 288 | 459 (p95 2,239) | **100** | 4,326 | 2,813 |

[M: `results/L-synthetic-final.json`, `results/M-synthetic-final.json`]

- **An in-process projection is 10 to 100 times faster than SQL on every graph workload**, and the gap grows with size. Unbounded reachability (Q5) is the workload that decides it. In SQL it is a breadth-first search driven one level at a time from Rust, because a recursive query has no visited set. That takes 73 s (SQLite) to 317 s (PostgreSQL) at L, against 3.7 s in petgraph. [M, V: `NOTES.md`]
- **Neither graph database earned its place.** Neo4j was slower than PostgreSQL's SQL on Q5 at L, and 180 times slower than petgraph on on-demand diffs (76.8 s against 0.42 s). Its costs are the Bolt round trips, loading each on-demand projection over the network, and node-uniqueness checks applied after expansion. LadybugDB was better than Neo4j at M but 5 to 30 times behind petgraph, and failed at L under the memory limit given. [M]
- Simple SQL graph steps are not slow everywhere. PostgreSQL's per-step plan serves Q6 at L in 5 ms, and SQL Q1 at 12 hops stays under 1 s at L. **The projection is needed for unbounded reachability, long path enumeration and cross-commit graph diffs, not for neighbourhood lookups.** [M]

### 4.2 Keeping the projection current

| | S | M | L |
|---|---|---|---|
| petgraph full build from PostgreSQL (fetch + build), s | 0.01 | 0.06 | 0.31 |
| petgraph incremental update after a commit (staleness), ms | 1.1 | 1.8 | 1.9 |
| petgraph memory estimate, MB | 0.9 | 7.4 | 45 |
| Neo4j full build, s | 0.86 | 2.3 | 6.0 |
| Neo4j incremental update, ms | 13 | 17 | 20 |
| LadybugDB full build, s | 0.11 | 0.19 | failed |
| LadybugDB incremental update, ms | 54 | 69 | failed |

After every commit the incremental result equalled a full rebuild, at every size, for every projection that ran. [M: `projection incremental == rebuild`]

### 4.3 Relational workloads: SQLite against PostgreSQL

Size L:

| Workload | sqlite | pg | sqlite-delta | pg-delta |
|---|---|---|---|---|
| Q3 claims for a requirement, with contradictions | 4.9 | 12.8 | 13.8 | 21.1 |
| Q7 run-to-run diff | 128 | 19 | 132 | 19.5 |
| Q8 run listing / blob fetch | 0.15 / 0.01 | 0.55 / 0.08 | same | same |
| Q2 flow diff | 44 | 32 | 62 | 64 |
| Q6 full export, rows/s | 1.02 M | 0.94 M | 0.96 M | 1.24 M |
| W1 full load, time to usable, s | 3.4 | 5.2 | 3.6 | 5.5 |
| W2 commit changing ≤ 2 files | 5.0 | 6.8 | **0.74** | 3.5 |
| W2 commit at 10% churn | 133 | 203 | 124 | 203 |
| W3 claim status change | 0.02 | 0.51 | 0.02 | 0.38 |
| W4 append a 10 MB blob | 20 | 116 | 20 | 114 |
| Snapshot resolution added to every read | 0.26 | 1.1 | 10.8 | 19.5 |

[M: `results/L-synthetic-final.json`]

- **Single-user latency favours SQLite** on point reads and small writes, by 2 to 25 times. Part of the write gap is durability. SQLite in WAL mode with `synchronous=NORMAL` does not sync at commit; PostgreSQL with `synchronous_commit=on` does. [V: `NOTES.md`]
- **PostgreSQL is faster on joins over large sets** (Q7 6.6 times faster) and on per-step graph lookups.
- Every relational workload is under about 200 ms at L on both engines, so none of them decides the choice.

### 4.4 Concurrency: the deciding difference between SQLite and PostgreSQL

| Size L | sqlite | sqlite-delta | pg | pg-delta |
|---|---|---|---|---|
| D2: reader p95, idle → during writes (ms) | 443 → 820 | 446 → 784 | 412 → 461 | 412 → 481 |
| D2: writer commits/s while serving readers | 25 | 42 | 31 | 41 |
| D3: commits/s with 1 → 8 concurrent analyses | 13 → 14 | 20 → 20 | 19 → 68 | 27 → **100** |
| D3: reader p95 at 8 analyses (ms) | 1,505 | 1,491 | 805 | 758 |
| Errors (busy, conflict, reader) | 0 | 0 | 0 | 0 |

| Size M | sqlite | sqlite-delta | pg | pg-delta |
|---|---|---|---|---|
| D3: commits/s with 1 → 8 concurrent analyses | 20 → 16 | 36 → 32 | 32 → 92 | 44 → **153** |

[M]

**SQLite's write throughput does not grow with concurrent analyses; PostgreSQL's grows 3.5 to 5 times from 1 to 8.** Readers degrade far less on PostgreSQL. This is the hosted, multi-tenant mode the user put in the long-term vision.

### 4.5 Versioning: flat manifest against checkpoint + delta

| | M flat | M delta | L flat | L delta | Cal.com flat | Cal.com delta |
|---|---|---|---|---|---|---|
| Manifest rows | 3.2 M | 66 k | 2.9 M | 71 k | 13.3 M | 225 k |
| pg store on disk after history, MB | 1,424 | 592 | 2,058 | 1,773 | 2,688 | 1,463 |
| sqlite store on disk after history, MB | 307 | 183 | 833 | 720 | 1,034 | 472 |
| pg history replay, s | 9.9 | 4.9 | 10.4 | 7.1 | 32.0 | 13.7 |
| sqlite history replay, s | 24.0 | 4.2 | 15.3 | 7.5 | 197 | 12.0 |

[M: `results/{M,L}-synthetic-final.json`, `results/R-real-final-cal.com.json`]

- **Delta wins clearly on space and on write cost**, and the gap grows with history length. With flat manifests the manifest was 56 to 71% of the whole store on real histories. With delta it was 1 to 2%.
- Delta's cost is a snapshot resolution of 4 to 20 ms before each read. It is paid once per snapshot and can be cached for a session or a projection. [A]
- **Checkpoints at K = 64 dominate on long linear histories.** On Cal.com there were 225k checkpoint rows against 19k pure-delta rows. Choosing K, or checkpointing by size rather than by count, is open.
- Branches and merges worked in both forms with no special case. Q2 was checked parent against child, branch head against branch head, and merge against each parent. [M: correctness]

### 4.6 Footprint and operations

| Size L | sqlite | pg | pg+petgraph | pg+neo4j |
|---|---|---|---|---|
| Disk after history (flat), MB | 833 | 2,058 | 2,074 | 2,058 plus the Neo4j store |
| Engine memory, MB | 158 (SQLite allocator) | 562 (RSS sum, overstated) | 562 + 45 | 562 + 2,326 |
| Cold start (engine + first query), s | 0.01 | 0.18 | 0.29 with projection | 6.6 with projection |
| Distribution | in the binary | 261 MB PostgreSQL binaries, downloaded once (26 s first setup) | same as pg | plus a JDK (335 MB) and Neo4j (145 MB) |

[M; distribution sizes by `du` on `.tools/`]

- PostgreSQL stores 1.6 to 2.5 times more on disk than SQLite for the same rows.
- PostgreSQL's memory figure sums RSS across backends, which counts shared buffers more than once, so it overstates. [A]

### 4.7 Implementation cost

| | Lines of Rust (non-empty) | Notes |
|---|---|---|
| SQLite backend | 727 | Engine-specific SQL needed for Q7 (no efficient FULL JOIN) and Q5; paths as comma strings |
| PostgreSQL backend | 808 | Parameter type guards in SQL text; ANALYZE after bulk writes is mandatory, otherwise plans depend on autovacuum timing (3.8 s against 9 ms) |
| petgraph projection | 292 + 342 shared | Hand-written traversals; no server, no query language |
| LadybugDB projection | about 435 | Unsafe self-referencing connection; no index on edge properties; engine path bug; the crate's build script downloads a prebuilt native library with no checksum, from the latest release unless a version is pinned |
| Neo4j projection | about 600 | Pre-release driver (stable `neo4rs` does not speak Neo4j 5's Bolt); server lifecycle leaked through the projection trait; one shared database per server in Community, so one label per projection |

[V: `NOTES.md`; line counts by `wc`]

Maintaining two SQL dialects behind one interface cost several engine-specific query texts and workarounds. One contract test suite caught every semantic difference, which supports the interface design in `storage-architecture-comparison.md` section 6.

## 5. What the measurements say about the user's preferences

| Preference going in | Measurement |
|---|---|
| Relational system of record | Supported. Every relational workload runs in under about 200 ms at L, on either engine. |
| PostgreSQL rather than SQLite | Supported by concurrency, not by speed. SQLite is faster for one user. Only PostgreSQL scales with concurrent analyses (D3) and keeps reader latency flat during writes. That matters because hosted multi-tenant use is in the vision. |
| A graph projection only if justified | Justified, for unbounded reachability, long path enumeration and cross-commit graph diffs: 10 to 100 times faster, and the SQL alternative takes minutes at L. |
| Which projection | An **in-process** projection (petgraph) beat both graph databases on every graph workload and on build and update cost, with no extra process. Neo4j and LadybugDB did not earn their operational cost. |
| No two authoritative databases | Holds. The projection is rebuilt from PostgreSQL in under 0.4 s at L, updated in about 2 ms per commit, and checked equal to a rebuild. |
| Git branches and merges | Supported by manifests of immutable unit versions. Checkpoint + delta storage is 20 to 60 times smaller than flat and faster to write. |

## 6. Recommendation [P]

1. **System of record: PostgreSQL**, behind the workload-shaped storage interface, run as an embedded child process (`postgresql_embedded`) for the local CLI and as a normal server when self-hosted or hosted. One engine and one SQL dialect in every deployment mode.
2. **Versioning: immutable unit versions with checkpoint + delta manifests** against the first parent, with snapshot resolution cached per session. The checkpoint policy is to be tuned; K = 64 is too dense for long linear histories.
3. **Graph queries: an in-process, rebuildable projection** built from PostgreSQL. Keep one projection per served snapshot (normally each branch head); build one on demand for other commits; update it incrementally after each commit. The engine is a hand-written graph over petgraph's storage, or an equivalent in-memory structure. Simple neighbourhood and impact lookups stay in SQL.
4. **No graph database for now.** Revisit only if a workload appears that needs a query language over the graph, or a graph that does not fit in memory. Even L needed only about 45 MB.
5. **Keep the contract test suite and the reference implementation** from the prototype as the specification of the storage interface. They are what made eight candidates comparable, and they make a later engine change an adapter plus a green test run.

**What this rejects.** SQLite as the only store: it cannot scale with concurrent analyses. Neo4j and LadybugDB: slower than an in-process graph at our sizes, with operational and supply-chain costs. Flat per-commit manifests: they would dominate storage on real histories.

**Choices left to the user:**

- **SQLite for a strictly local mode.** It is faster for one user and has no child process. The cost is a second SQL dialect for the life of the product. My recommendation is no.
- **Projection memory in hosted use.** About 45 MB per served snapshot at L. A tenant with many active branches multiplies it, so an eviction policy will be needed. To settle in the architecture ticket.

## 7. Limits and risks

- **One machine, macOS, a fast SSD.** `fsync` on macOS does not flush the drive cache, so durable-write costs on Linux servers will differ. [A]
- **Synthetic content.** Real data supplied structure and history only. Claims, evidence, flows and categories are generated, and their real distribution is unknown until the engine exists.
- **The harness runs in the same process as SQLite, petgraph and LadybugDB**, while PostgreSQL and Neo4j are separate processes. In-process candidates avoid IPC costs that a separate MCP server process would pay. [A]
- **Engine configuration was close to defaults**, with ANALYZE after bulk writes. PostgreSQL ran with default `shared_buffers`; Neo4j with a 1 GB heap and 512 MB page cache; LadybugDB with a 1 GiB buffer pool. Tuning could change individual numbers, though probably not the order. [A]
- **Unexplained PostgreSQL plan variance on Q2 edge diff at M** (p50 459 ms, p95 2.2 s for branch heads). Forcing custom plans helped only partly; the cause is not established. [M: `results/dev/M-synthetic-pg-forcecustom.json`]
- **Suspicious low value.** The `sqlite-delta` second-process reader shows 0.1 ms, which needs checking. [M, unexplained]
- **Not measured:** cold start with an empty OS cache; the export and import round trip between engines; behaviour on Linux; more than one tenant per PostgreSQL instance.

## 8. Remaining uncertainty

- Whether the projection's memory stays small for real Application Knowledge Models, which are not yet built. The measured structural graphs suggest yes. [A]
- The checkpoint policy for long histories.
- Whether hosted use needs one projection per branch head or a shared one with commit filtering.
- The PostgreSQL plan variance above.

## 9. Stopped early, by the user's decision (2026-12-09)

The user stopped the remaining runs once the evidence was sufficient for the decision. Further results could not have changed the choice. Not run:

- **Sentry** (655k real relations, 2,000 real commits with 39 merges): only `sqlite` completed, and it passed correctness (`results/R-real-final-sentry.json`). On SQLite, Q5 took 1.5 s and Q2 edge diff 2.5 s. Q1 paths grew from 0.3 s at 5 hops to 2.2 s at 7 hops, with up to 320k paths per category, a much denser structure than the synthetic sets. The other seven candidates were measured on Sentry only in development runs (`results/dev/R-real-sentry.json`), which show the same order: SQL Q5 1.4 to 3.3 s against 31 ms in the petgraph projection.
- **`pg+ladybug` at L with a larger buffer pool.** Whether LadybugDB fails at L only because of its 1 GiB configuration stays open. It does not affect the recommendation: at M, with a working configuration, LadybugDB was already 5 to 30 times slower than petgraph.
