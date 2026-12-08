Status: draft
Date: 2026-12-08
Ticket: [#23 Storage architecture candidates for the knowledge model, judged against defined workloads](https://github.com/danielrispler/appintel/issues/23)

# Storage architecture for the Application Knowledge Model

Labels: **[V]** verified in a primary source (URL or path given), **[VC]** vendor claim (the project's own statement or benchmark, not independently checked), **[A]** assumption or proposal of this document. Nothing was built, installed or run.

## Short answer

No candidate wins on every workload, and no published benchmark covers the scale AppIntel needs (10^4 to 10^6 relations per repository). The comparison therefore rests on structural fit, verified limits and operating facts, and a prototype has to settle performance. Ranked against the workloads in section 1, weighting suitability, performance, maintainability and migration cost above simplicity:

1. **PostgreSQL as the system of record** (plain relational schema, recursive CTEs with built-in `SEARCH` and `CYCLE`, range types and temporal keys). It is the only candidate that serves all three deployment modes (local CLI, CI or MCP, hosted) without changing engines. Main cost: a server process from day one, although a Rust crate can download or bundle it and start it as a child process. It has no graph query language: Apache AGE is an optional extension with open performance issues, and SQL/PGQ was committed and then reverted before PostgreSQL 19.
2. **SQLite as the system of record**, optionally with an in-memory graph projection in Rust. This was the earlier recommendation. It has the best local footprint and the strongest format guarantee, and covers the local CLI and same-host CI or MCP use. Main cost: one writer at a time, same host only, and no built-in cycle or path tracking. A hosted multi-writer future means moving to a client/server engine. If the schema stays portable that is a migration to PostgreSQL rather than a redesign.
3. **A relational system of record plus a disposable embedded graph projection** (LadybugDB, the active MIT fork of Kùzu, or DuckDB). It adds native variable-length, shortest-path and path-mode queries where SQL is weakest, and keeps provenance in the relational store. Main cost: two engines kept in sync, and a young fork with no promised storage compatibility. That risk is smaller for a projection that can be rebuilt.
4. **Neo4j Community**, alone or beside a relational store. It has the richest path language and tooling. Main costs: a JVM server, no officially supported Rust driver (only a Neo4j Labs crate, unsupported by Neo4j), GPLv3 for Community, clustering and online backup only in the commercial Enterprise edition, and no native statements about relations, so claims must be reified as nodes.
5. **PostgreSQL + Apache AGE** as one engine with both SQL and Cypher: attractive on paper, held back by open performance issues and by a release that lags each PostgreSQL major.
6. **LadybugDB alone** as the system of record, then **DuckDB/DuckPGQ** and **Oxigraph**, each strong on one axis (in-process graph speed, analytics, RDF statements about statements) and weak as the durable, concurrent, provenance-first store.
7. **MongoDB** last: `$graphLookup` returns the set of documents reached, not the paths, and the server licence is SSPL, which is not an OSI-approved open-source licence.

Independently of the choice: keep the code-level graph in the analysis engine and store only derived flows and claims (hybrid H3, detail in ticket #22). Put the store behind a workload-shaped Rust interface with engine-independent identities and a canonical export, so that any later move is an export, an import and a contract test.

Where this departs from the earlier recommendation: its facts about SQLite check out, but it did not consider PostgreSQL or concurrent and hosted use, and it missed the maintained Kùzu fork (the fork it did name, Kineviz/bighorn, is now archived). Section 9 has the detail.

## 1. Workloads (defined before any candidate was compared)

The workloads come from the map (issue #1): the evaluation dimensions (architecture understanding, requirement applicability and gap detection, evidence quality and traceability, consistency across repeated runs, knowledge reuse and regression detection after a code change), the open areas (change analysis, verification and evidence, runtime analysis, delivery to coding agents through MCP and CI) and the settled note that the PoC is a local CLI whose model must be inspectable on its own. All sizes and rates below are **[A]**: no AppIntel model exists yet, and a prototype must replace them with measurements.

### 1.1 What the store holds (two graphs, not one)

The single most important assumption: there are two graphs of very different size.

- **Code-level graph** (AST, CFG, call graph, data dependence) as produced by an analysis engine such as Joern. For scale, Joern's own changelog reports a Linux 4.1 CPG at 48M nodes and 431M edges, 20 GB heap after import ([V] `joern/changelog/4.0.0-flatgraph.md`, author's "rough measurements" on one workstation). This graph is rebuilt by the engine and queried in place.
- **Application Knowledge Model**: services, deployables, endpoints, datastores, queues, external providers, data categories, fields, flows (summarised from code-level paths), requirements, claims, evidence, runs. This is what AppIntel owns, versions and must keep. It holds a summary of code-level paths (a flow with its hops and evidence locators), not the full code graph. **[A]**

Whether the knowledge store must also hold the code-level graph is the hinge of the whole comparison. This document assumes it does not (it stores derived flows plus pointers to the producing run), and treats "query the engine's graph in place" as hybrid H3 (section 3.6). If that assumption fails, the size estimates below grow by two to three orders of magnitude and the ranking changes (section 5).

### 1.2 Size estimates per repository [A]

| Item | S: PoC test app (~50k LOC, 1 to 5 services) | M: mid-size product (~500k LOC, 10 to 30 services) | L: large monorepo or hosted tenant (~5M LOC, 100+ services) |
|---|---|---|---|
| Entities (services, endpoints, stores, fields, symbols of interest, data categories) | 1k to 5k | 10k to 50k | 100k to 500k |
| Relations (calls, reads, writes, sends, flows-to, part-of) | 5k to 30k | 50k to 500k | 0.5M to 5M |
| Claims (statements with status, confidence, validity) | 2k to 20k | 20k to 200k | 0.2M to 2M |
| Evidence items (file and line locators, tool output refs, runtime observations, AI rationale) | 5k to 50k | 50k to 1M | 1M to 10M |
| Versions kept (analysed commits) | 10 to 100 | 100 to 1,000 | 1,000+ |
| Rows with validity ranges after N commits | grows with churn, roughly 1 to 3 times the single-snapshot size | same | same |

Derivation: claims and evidence scale with the number of personal-data-touching code sites and declared facts, not with total LOC; one claim typically carries 1 to 10 evidence items. With validity ranges (a row lives from the commit it appears to the commit it disappears), history costs roughly the churn, not versions times size.

Hosted use multiplies by tenants and repositories (10 to 1,000 repositories per installation), but each query is scoped to one repository and commit.

### 1.3 Query workloads

Each workload has an id used in the comparison. "Hops" counts relation edges.

| Id | Query (example wording) | Shape | Frequency and latency target |
|---|---|---|---|
| Q1 | Which external hosts receive data category C, through which services and flows, with what evidence? | Variable-length path from a data-category node to external-provider nodes, 2 to 12 hops, return every path with per-edge evidence and claim status | Per report and per interactive question; under 1 s at M |
| Q2 | What changed between commits A and B in flows that touch personal data? | Temporal: the set of flows (and their claims) valid at A minus valid at B and back, filtered by reachability from a personal-data node | Per commit in CI; under a few seconds at M |
| Q3 | Every claim supporting requirement R, its status, its evidence, and any contradicting claim | Statements about statements: requirement to claims to evidence, plus claims about claims (contradicts, supersedes, verified-by); 2 to 4 joins, wide rows | Per report, many times; under 100 ms each at M |
| Q4 | What is affected by a changed file F? | Reverse traversal: file to evidence to claims to flows to requirements; unbounded in principle, usually under 6 hops | Per commit; drives incremental re-analysis; under 1 s at M |
| Q5 | Is there any path from any personal-data source to any sink outside the trust boundary? Bounded and unbounded reachability, cycle-safe, shortest path | Transitive closure or all-pairs reachability over the flow subgraph | Per full analysis; seconds acceptable at M, minutes at L |
| Q6 | Ad-hoc inspection: show me everything known about service S; export the whole model at commit A | Neighbourhood expansion (1 to 2 hops) and full ordered scan | Interactive and per export |
| Q7 | Consistency: which claims differ between run 1 and run 2 at the same commit? | Set difference over claims keyed by a stable identity | Per evaluation run (repeated runs are an evaluation dimension) |
| Q8 | Operational: list runs, tool versions, LLM calls, tokens, cost and duration; fetch the stored tool output behind an evidence item | Plain relational and blob reads | Per run and per audit |

### 1.4 Write workloads

| Id | Write | Shape |
|---|---|---|
| W1 | Full analysis of one commit | Bulk insert of the whole model: 10^4 to 10^6 rows at S to M, in one transaction or a few |
| W2 | Incremental update after a commit | Replace the facts owned by the changed files or analysis units (Glean-style ownership, see the prior research), close the validity of removed claims, open new ones; touches 0.1% to 10% of rows |
| W3 | Claim status change | Single-row updates when a claim is verified, contradicted or confirmed by the user; must keep history |
| W4 | Operational append | Runs, LLM calls, timings, raw tool output (blobs from KB to tens of MB) |

### 1.5 Concurrency and deployment modes

| Mode | Writers | Readers | Notes |
|---|---|---|---|
| D1: local CLI (PoC) | one process | the same process, plus a user inspecting the model | Must work offline, no service to start is preferred but not required |
| D2: continuous local or CI | one analysis writer per repository | an MCP server answering coding agents, CI jobs reading the last model | Concurrent reads during a write |
| D3: hosted, multi-tenant | many concurrent analyses (one per repository or branch) | many users and agents | Isolation per tenant, backups, access control, horizontal growth |

### 1.6 Non-functional requirements from the project principles

- **N1 Provenance**: every claim and every relation traces to evidence and to the run that produced it; contradictory claims coexist (`AGENTS.md`, epistemic rules).
- **N2 Inspectability**: the model can be dumped in a deterministic, diffable form (map, issue #1).
- **N3 Replaceability**: the store sits behind an internal interface of a Rust modular monolith; external engines through adapters (ticket brief).
- **N4 Open source first**, licence compatible with shipping a commercial product (`AGENTS.md`).
- **N5 Avoid an expensive migration**: the choice for the PoC should survive into D2 and ideally D3, or the exit should be cheap.

## 2. Question and candidates

Question (ticket #23): judged against the workloads above, which storage architecture suits the Application Knowledge Model in the long term? What does keeping the knowledge graph apart from operational data cost, and what must the storage interface look like so that the store can be replaced later?

Candidates examined, with the version or commit read on 2026-12-08. Repository facts come from `gh api repos/<repo>` (licence, archived flag, last push), `gh api repos/<repo>/releases/latest` and `gh api repos/<repo>/commits/HEAD`; crate versions come from `https://crates.io/api/v1/crates/<name>`. Files were read through the GitHub contents API at the commit shown. Nothing was cloned, built or run.

| Id | Candidate | Version / commit read | Licence | Maintenance on 2026-12-08 |
|---|---|---|---|---|
| A | SQLite via `rusqlite` | rusqlite 0.43.0 @ `993353cf`, bundled SQLite 3.55.0 (`libsqlite3-sys/sqlite3/sqlite3.h`) | SQLite public domain; rusqlite MIT | active [V] |
| B | PostgreSQL (plain SQL) | PostgreSQL 19.0 released 2026-11-19 ([versioning page](https://www.postgresql.org/support/versioning/)); master @ `a2d14299` is `20devel` (`configure.ac`) | PostgreSQL Licence | active [V] |
| B' | Ways to run PostgreSQL locally | `postgresql_embedded` 0.22.0 @ `5d93f1a3`; PGlite @ `1109eab6` | MIT/Apache-2.0; PGlite Apache-2.0 or PostgreSQL | active [V] |
| C | Apache AGE (Cypher extension for PostgreSQL) | @ `2c8be68f`; latest releases `PG18/v1.8.0-rc0` (2026-07-09), `PG15/v1.8.0-rc0` (2026-09-19) | Apache-2.0 | active, 68 commits since 2026-06-01, about 20 authors [V] |
| D | Neo4j Community | `neo4j/neo4j` @ `2994b43b` (2026-10-20); docs list 2026.10 as current; Rust crate `neo4rs` 0.9.0-rc.11 @ `6426e7c7` | Community GPLv3 (`LICENSE.txt`); Enterprise under the Neo4j Software Agreement; neo4rs MIT | active [V] |
| E | LadybugDB (Kùzu fork) | @ `c7427155`, release v0.23.1 (2026-11-29); Rust crate `lbug` 0.23.1; `ladybug-rust` @ `63b7c8db` | MIT | active: 10 releases since 2026-09-08; of the last 100 commits, 43 by one author [V] |
| F | DuckDB + DuckPGQ | DuckDB v2.0.1 @ `ba4ab489`; duckpgq-extension @ `bc47c76d`; `duckdb` crate 1.20001.0 | MIT | DuckDB active; DuckPGQ "a research project and a work in progress" (README) [V] |
| G | Oxigraph | v0.5.13 (2026-10-22) @ `a53feb47` | Apache-2.0 or MIT | active [V] |
| H | MongoDB | `mongodb/mongo` @ `7bf4e16f`; Rust driver `mongodb` 3.10.2 | Server SSPL v1 (`LICENSE-Community.txt`); driver Apache-2.0 | active [V] |
| x | Kùzu | v0.11.3, archived | MIT | archived 2025-10 [V] |
| x | Kineviz/bighorn (Kùzu fork named in the earlier research) | last push 2026-08-10 | MIT | **archived** (`archived: true`) [V] |
| x | predictable-labs/ryugraph (Kùzu fork) | v25.9.2 (2025-12-06), last push 2026-01-20 | not detected by GitHub | quiet since January 2026 [V] |
| x | CozoDB | @ `481af058` (2024-12-04) | MPL-2.0 | stalled [V] |
| x | Memgraph | v3.14.0 | BSL 1.1 and Memgraph Enterprise Licence (`LICENSE`) | active, not open source [V] |
| x | FalkorDB | v6.2.1 | SSPL-1.0 or AGPL-3.0 (`LICENSE`) | active [V] |
| x | Turso (SQLite rewrite in Rust) | v0.8.4 @ `b414fb41` | MIT | active, pre-1.0; MVCC mode "experimental" (`COMPAT.md`) [V] |

Also present but read only at the metadata level (licence, last push, description), not evaluated: TypeDB 3.15.0 (MPL-2.0), TerminusDB v12.0.9 (Apache-2.0, "Knowledge Graph Database with Version Control"), XTDB v2.2.1 (MPL-2.0, "immutable SQL database ... time-travel"), HelixDB v3.9.0 (Apache-2.0), agdb v0.18.0 (Apache-2.0, two authors), IndraDB v5.0.0 (MPL-2.0, last push 2025-08-16), SurrealDB (BSL 1.1, per the earlier research). TerminusDB and XTDB are the two worth a closer look if built-in versioning (Q2) turns out to dominate. [V metadata only]

Hybrids considered (section 5): **H1** relational system of record with an in-memory projection in Rust (`petgraph` 0.8.3, Apache-2.0/MIT; or `ascent` 0.8.1, MIT, "Logic programming in Rust"); **H2** relational system of record with a disposable embedded graph projection (LadybugDB or DuckDB); **H3** query the analysis engine's own graph in place (Joern), keeping only summaries in the store; **H4** a graph database for the knowledge graph beside a separate store for evidence, runs and blobs.

## 3. Comparison against the workloads

### 3.1 Fit per workload (expressiveness and verified limits, not measured speed)

Ratings: **good** (native and documented), **adequate** (works with hand-written patterns or known costs), **weak** (documented limit that hurts this workload).

| Workload | A SQLite | B PostgreSQL | C PG + AGE | D Neo4j CE | E LadybugDB | F DuckDB(+PGQ) | G Oxigraph | H MongoDB |
|---|---|---|---|---|---|---|---|---|
| Q1 paths with evidence | adequate: recursive CTE, cycles only blocked by `UNION` dedup; path and cycle tracking hand-written | good: `CYCLE ... SET is_cycle USING path` and `SEARCH` built in | good syntax, performance open (3.3) | good: quantified paths, `SHORTEST k`, `ALL SHORTEST`, `ANY` | good: `*min..max`, `SHORTEST`, `ALL SHORTEST`, `WSHORTEST`, `TRAIL`/`ACYCLIC`; default max 30 hops | adequate: `USING KEY` recursive CTEs; `GRAPH_TABLE` via research extension | adequate: SPARQL property paths give reachability, not paths [A] | weak: returns reached documents, "not guaranteed in any order", no path |
| Q2 diff between commits | good: validity columns, `EXCEPT` | good: plus range types, `WITHOUT OVERLAPS` temporal keys, `PERIOD` foreign keys | good (SQL side) | adequate: validity as properties filtered in every pattern | adequate: same; recursive filters allow node-only or rel-only predicates and their conjunctions | good | adequate: named graph per commit or validity triples | adequate |
| Q3 statements about statements | good: claims are rows, claim-to-claim foreign keys | good | good in SQL; Cypher edges cannot point at edges | adequate: a relationship always has one start and one end node, so a claim about a relation is a reified node | adequate: same as D | good | good model (RDF 1.2 reifiers) on a draft standard | adequate: embedded documents |
| Q4 impact of a changed file | good (indexed joins) | good | good | good | good | good | good | adequate |
| Q5 reachability and closure | adequate | adequate to good | good syntax | good | good | adequate | adequate | adequate: per-stage 100 MB memory before spilling |
| Q6 inspection and export | good | good | good | good | good | good | good | good |
| Q7 run-to-run difference | good (`EXCEPT`) | good | good | adequate | adequate | good | adequate | adequate |
| Q8 runs, costs, blobs | good | good | good | weak: needs a second store | weak: needs a second store | good | weak | good |
| W1 bulk load | good: one transaction | good: `COPY` | weak: open issue on MERGE of 10k+ edges | adequate [A] | good: `COPY FROM` [VC] | good: "Appends will never conflict" | good: `bulk_loader()` | good |
| W2 replace by owner | good | good | weak: open 1.8.0 regression, each `DELETE` costs about 1 ms per edge label | adequate | adequate | adequate: OLAP engine, frequent small updates [A] | adequate: transactions held in memory | good |
| D1 local CLI | good: in-process | adequate: child process | adequate | weak: JVM server, 2 GB minimum and 16 GB recommended for development | good: in-process | good: in-process | good: in-process | weak: server |
| D2 analysis + MCP readers | good on one host (WAL) | good | good | good | weak across processes: one READ_WRITE Database object, no read-only process beside it | weak across processes: one read-write process | weak: read-only beside a writer is "undefined behavior" | good |
| D3 hosted | weak: one writer per file, not over a network filesystem | good | good | adequate: clustering and online backup are Enterprise | weak | weak (Quack protocol exists, not examined) | weak | good |

Sources for the table: SQLite [lang_with](https://www.sqlite.org/lang_with.html), [wal](https://www.sqlite.org/wal.html), [whentouse](https://www.sqlite.org/whentouse.html); PostgreSQL 19 [queries-with](https://www.postgresql.org/docs/current/queries-with.html), [CREATE TABLE](https://www.postgresql.org/docs/current/sql-createtable.html); Neo4j [shortest paths](https://neo4j.com/docs/cypher-manual/current/patterns/shortest-paths/), [graph database concepts](https://neo4j.com/docs/getting-started/graph-database/), [requirements](https://neo4j.com/docs/operations-manual/current/installation/requirements/), [introduction](https://neo4j.com/docs/operations-manual/current/introduction/); LadybugDB [match](https://docs.ladybugdb.com/cypher/query-clauses/match), [concurrency](https://docs.ladybugdb.com/concurrency); DuckDB 2.0 [with](https://duckdb.org/docs/2.0/sql/query_syntax/with.html), [concurrency](https://duckdb.org/docs/2.0/connect/concurrency.html); [Oxigraph Store](https://docs.rs/oxigraph/latest/oxigraph/store/struct.Store.html); [MongoDB $graphLookup](https://www.mongodb.com/docs/manual/reference/operator/aggregation/graphLookup/); AGE issues [#2177](https://github.com/apache/age/issues/2177), [#2586](https://github.com/apache/age/issues/2586). All [V] except where marked.

### 3.2 Fit per criterion

| Criterion | A SQLite | B PostgreSQL | D Neo4j CE | E LadybugDB | F DuckDB | G Oxigraph |
|---|---|---|---|---|---|---|
| Persistence and format stability | "fully backwards compatible" on-disk format, support "through the year 2050" ([lts](https://www.sqlite.org/lts.html)) [V] | stable within a major; `pg_dump`/`pg_upgrade` across majors [A] | managed by the server [A] | single file since 0.11.0; no stated storage compatibility; upgrades via `EXPORT DATABASE` and `IMPORT DATABASE` into an empty database ([files](https://docs.ladybugdb.com/developer-guide/files), [migrate](https://docs.ladybugdb.com/migrate)) [V] | reads files from older versions since 0.10; forward compatibility "best effort" ([storage](https://duckdb.org/docs/2.0/internals/storage.html)) [V] | 0.5 auto-migrated older stores on first open (earlier research) [V] |
| Versioning and temporal queries | explicit columns | explicit columns plus range types, `WITHOUT OVERLAPS`, `PERIOD` foreign keys [V]; `UPDATE ... FOR PORTION OF` was reverted from master on 2026-09-15 (commit `a4b26b8f7cd`) [V] | properties [A] | properties [A] | explicit columns | named graphs [V] |
| Provenance (properties on relations, statements about statements) | rows and foreign keys | rows and foreign keys; JSONB for open-ended evidence | edge properties yes, edges on edges no [V] | same as Neo4j [A, property-graph model] | rows | RDF 1.2 triple terms and reifiers; RDF 1.2 Concepts is a Candidate Recommendation Draft dated 2026-11-16 ([W3C](https://www.w3.org/TR/rdf12-concepts/)) [V]; feature-flagged in Oxigraph (earlier research) |
| Transactions and concurrency | ACID; one writer at a time, readers do not block it; same host only [V] | ACID, MVCC, many writers [A, standard behaviour] | ACID [A] | "Serializable ACID transactions" [VC]; one READ_WRITE Database object per database [V] | MVCC in one process; one read-write process [V] | "repeatable read"; one read-write `Store` [V] |
| Rust integration | `rusqlite`, bundled C source [V] | `tokio-postgres` 0.7.19, `sqlx` 0.9.1 [V]; local server via `postgresql_embedded`, which downloads PostgreSQL at runtime or bundles it at compile time and runs it "in a separate process space" (README) [V] | `neo4rs`: "an experimental Neo4j Labs project and not part of Neo4j's supported product lineup" (README); latest is a release candidate [V] | `lbug` crate builds the C++ engine with `cmake` and `cxx` (`ladybug-rust/Cargo.toml`) [V] | `duckdb` crate, bundled [V]; community extensions such as DuckPGQ are installed at runtime (`INSTALL duckpgq FROM community`) [V] | native Rust, RocksDB is a C++ dependency [V] |
| Operational footprint | a library and a file | a server process, local or managed; backups, upgrades, roles | JVM server; Java 21 or 25 for 2025.10 [V] | a library and a file plus WAL [V] | a library and a file | a library plus a RocksDB directory |
| Licence | public domain [V] | PostgreSQL Licence [V] | GPLv3 Community; commercial Enterprise [V] | MIT [V] | MIT [V] | Apache-2.0 / MIT [V] |
| Maturity | very high [A] | very high [A] | high [A] | young fork, concentrated maintainership [V for the commit counts] | high (core); research (DuckPGQ) [V] | active, small team [A] |

PostgreSQL + AGE (C) shares B's rows, and adds: Cypher is called from SQL through `cypher('graph', $$ ... $$)` returning `agtype`, so any PostgreSQL Rust driver can send it. The official drivers are Go, Java, Node.js and Python, and Rust is community-only (README) [V]. AGE ships a release per PostgreSQL major: the PG18 release came 2026-01-21, four months after PostgreSQL 18 (2025-09-25). A `release/PG19/1.8.0` branch exists, but no PG19 release yet [V, `gh api` releases and branches]. MongoDB (H) is ACID across documents on a replica set [A], has an official Rust driver [V], and its server licence is SSPL [V], which conflicts with N4.

### 3.3 Published benchmarks and their caveats

No benchmark found covers this workload mix at this scale. What exists:

| Benchmark | Who ran it | Systems | What it shows | Caveats |
|---|---|---|---|---|
| Rivera Correa and Riedewald, "Efficient Path Query Processing in Relational Database Systems", [arXiv 2604.02553v2](https://arxiv.org/html/2604.02553v2) (Oct 2026) | Northeastern University authors, comparing their own technique (ReCAP on DuckDB 1.4.1) with the others | Neo4j CE 5.24.0, Memgraph 3.5.1, Kùzu 0.11.2, DuckDB 1.4.1, one unnamed commercial RDBMS | Path queries with property constraints (trail semantics) fail or time out in every general engine somewhere between 5 and 8 hops, on graphs from 5k vertices and 35k edges up. Example: on FinBench at 8 hops, Neo4j was 490 to 783 times slower than ReCAP; Kùzu used about 322 GB peak memory on LDBC100 Q4 at 5 hops. [V] | Preprint, not peer reviewed; the authors' own system wins; 768 GB server; no PostgreSQL or SQLite; no shortest-path queries; timeouts differ between experiments (2 h and 30 min) |
| Rusu and Huang, [arXiv 1907.07405](https://arxiv.org/abs/1907.07405) (2019) | University authors; the abstract says vendors were involved in tuning | Neo4j, TigerGraph on LDBC SNB SF1 to SF1000 | TigerGraph about 100 times faster on some complex and BI queries; "Neo4j finishes only 12 of the 25 business intelligence queries in reasonable time" [V abstract] | 2019 versions; scales far above AppIntel's; no relational or embedded engine |
| Apache AGE versus Neo4j | none: issue [#2238](https://github.com/apache/age/issues/2238) asks for one; the reply says "there's no official benchmark, but Neo4j is generally faster on multi-hop queries" | — | A reply on an open issue, with no data behind it [V that it was said] | Not a benchmark |
| Joern flatgraph changelog | Joern maintainer, "rough measurements" on one workstation | Joern 2 against Joern 4 | Linux 4.1 CPG: 48M nodes, 431M edges, 20 GB heap, 400 MB on disk [V] | Code-level graph, single run; relevant only for scale (section 1.1) |

Not used: Pacaci et al., "Do We Need Specialized Graph Databases?" (GRADES 2017). The PDF was found at `event.cwi.nl` but could not be read here. The Kùzu CIDR 2023 paper and slides were written by its developers and were not read. No audited LDBC result was found for any candidate here (not searched exhaustively).

What this means for the workloads [A]: the published failures happen when all constrained paths are enumerated over 10^5 or more edges at 5 or more hops. Native graph engines are not exempt. Q1 and Q5 must therefore be designed as bounded queries over a summarised flow subgraph: reachability first, then the paths behind a specific pair. No engine choice removes that design constraint. At sizes S and M, bounded queries are plausibly fast on every candidate, but nobody has measured it, so section 7 has to.

## 4. Trade-offs the tables hide

- **The reification tax falls on graph engines, and AppIntel needs it everywhere.** Every relation in the model must carry evidence, status and run lineage, and may be contradicted by another claim (N1). In a property graph a relationship can have properties but cannot be the endpoint of another relationship [V, Neo4j concepts]. So "claim X supports requirement R" or "claim Y contradicts the flow S to H" turns each relation into a node with two edges. That doubles the hops in Q1 and Q5 and gives back part of the traversal advantage [A]. In a relational schema a claim is a row and statements about it are foreign keys. RDF 1.2 is the only model with native statements about statements, and it is still a draft.
- **Single-writer engines are fine for the PoC and limit D2.** SQLite allows readers alongside a writer across processes on one host. LadybugDB, DuckDB and Oxigraph allow one read-write handle and no reader processes beside it [V]. An MCP server answering agents while `appintel analyse` writes therefore has to run in the same process, or go through a server. That is an architectural constraint, not a speed question.
- **Disposable projections soften maturity risk.** LadybugDB has no storage-compatibility promise and a short history as a fork. As a system of record that is a migration risk. As a projection rebuilt from the system of record on each version, it costs only rebuild time [A].
- **Graph query languages move the complexity; they do not remove it.** Cypher makes Q1 short. Validity filtering (Q2), evidence joins (Q3) and run comparison (Q7) then become predicates on every pattern element, and their cost in each engine is unmeasured. In SQL, Q1 is long but everything else is plain [A].
- **PostgreSQL's graph story is in flux.** SQL/PGQ was committed on 2026-03-16 (`2f094e7ac69`) and reverted on 2026-09-07 from master (`b1f106c80cb`) and from `REL_19_STABLE` (`2b9e1aff4d3`; [pgsql-committers](https://www.postgresql.org/message-id/E1x3f62-00000003sxF-0zQO@gemulon.postgresql.org)). Master's `kwlist.h` at `a2d14299` has no `graph_table` keyword [V]. It may return in a later major. When is unverified.
- **The setup cost of PostgreSQL in a CLI is real but bounded.** `postgresql_embedded` gives an "embedded-like experience" by running PostgreSQL as a child process. The binaries are downloaded at runtime or bundled at compile time [V]. Cold-start time, binary size, port and socket handling on user machines, and antivirus interference are unmeasured. PGlite is single-user and runs in a JavaScript host ("PGlite is single user/connection") [V], so it is not a Rust embedding.

## 5. Hybrids and the question of separation

| Hybrid | What it is | Gains | Costs |
|---|---|---|---|
| H1 relational record + in-memory projection | Load the flow subgraph at commit A into `petgraph` or an `ascent` Datalog program for Q1 and Q5 | No second engine on disk; Rust-native closure and paths; projection is per process and disposable | Projection build time on each start; memory grows with the model; Datalog or graph code is AppIntel's to maintain [A] |
| H2 relational record + embedded graph projection | Rebuild a LadybugDB (or DuckDB) database from the record per commit or per session | Native path syntax and engine optimisations for Q1 and Q5 | Two engines and a sync step; native build of a C++ engine; projection staleness [A] |
| H3 engine graph in place | Keep the code-level graph inside Joern (flatgraph) and query it there; store only derived flows, claims and a pointer to the producing run | Avoids storing 10^7 to 10^8 code nodes; matches the earlier recommendation and ticket #2 | Query latency and lifecycle of an external JVM process; detail is ticket #22's |
| H4 graph DB + separate store | Neo4j or LadybugDB for entities and relations; relational or object store for runs, evidence and blobs | Each store does what it is best at | Two systems of record (below) |

**Separation.** Keeping operational data (runs, LLM calls, costs, raw tool output) apart from the knowledge graph is cheap when one store stays the only system of record and the other is derived or append-only. Raw blobs can live as files addressed by content hash, with only the hash in the database [A]. It is expensive when both stores are authoritative (H4):

- **No atomic commit across stores.** A crash between "claims written" and "evidence written" leaves dangling references. The usual fixes are an outbox and idempotent replay, or ordered writes with a repair pass [A].
- **Identity has to be global and engine-independent.** Engine node ids and SQLite rowids cannot cross the boundary. Use content-derived or minted keys (SCIP-like symbols, purl, `kind:namespace/name`, as the earlier research proposed) [A].
- **Cross-store queries are joins in application code.** Q3 and Q1-with-evidence span both stores, so they become N+1 round trips or bulk fetches [A].
- **Backups and versions must be aligned.** Restoring one store to commit A means restoring the other to A as well [A].

Rule of thumb [A]: one system of record, with projections and blob storage derived from it, keeps the two-store costs near zero while still letting a graph engine serve the graph-heavy queries.

## 6. The storage boundary in a Rust modular monolith (proposal)

What the interface needs [A]:

1. **Workload-shaped operations, not a generic graph API.** For example `flows_reaching(category, sink_kind, at_commit, max_hops)`, `diff(commit_a, commit_b, filter)`, `claims_for(requirement, at_commit)`, `affected_by(files, at_commit)`, `replace_owned(owner_units, facts, run)`, `export(at_commit) -> canonical stream`. A generic `traverse()` leaks the engine's semantics. Named operations can be re-implemented per engine and tested.
2. **Engine-independent identity and time.** Stable string or 128-bit keys minted by AppIntel; every read takes `at_commit` (and optionally `as_of_run`); validity lives in the domain model, not in engine features.
3. **A write unit that matches W2.** "Replace all facts owned by these units, in one transaction, recording the run" is the primitive. Bulk load is the same call with every unit.
4. **A canonical export and import** (sorted JSON lines or N-Quads), which also serves inspectability (N2). It turns any migration into export, import and contract tests.
5. **One contract test suite** with fixed small and medium fixtures, expected answers and timing budgets per workload, run against every adapter.

What tends to leak [A]:

- Query-language semantics: path modes (walk, trail, acyclic), duplicate rows from recursive CTEs, hop limits (LadybugDB defaults to 30 [V]), result ordering ("not guaranteed in any order" in MongoDB [V]).
- Transactions and concurrency: single writer versus MVCC; busy and conflict errors that need a retry (DuckDB's optimistic conflicts [V], SQLite's busy timeout); isolation level differences (Oxigraph "repeatable read" [V]).
- Types: SQLite's weak typing versus strict engines (DuckDB rejects mismatched values when attaching SQLite [V]); null semantics; JSON support.
- Process model: in-process engines that forbid a second process (section 4) change how the CLI and MCP server are deployed. An interface cannot hide that.
- Performance shape: an interface that is cheap on one engine (many small calls in-process) is slow on a server engine (round trips). Batch-oriented methods avoid this.

## 7. What a prototype must measure

A throwaway prototype ticket, run on synthetic models at sizes S, M and L (section 1.2) and on one real model extracted from a test application [A]:

1. Latency p50/p95 for Q1 to Q8, with Q1 and Q5 swept over 2 to 12 hops in both reachability-only and path-returning forms, to find where each engine starts enumerating too many paths.
2. W1 bulk-load time and W2 incremental replace at 1% and 10% churn, with 100 and 1,000 commits of validity history (Q2 cost grows with history).
3. D2: reader latency while a writer runs; whether an MCP-style reader process can coexist with the writer.
4. Footprint: binary size, cold start (including a PostgreSQL child process), resident memory, disk size per model.
5. Code cost: lines and complexity of the query code per workload in SQL and in Cypher, including validity and evidence filters, and the effect of reifying claims on Q1 hop counts.
6. Export and import round trip time between the chosen pair (the migration cost, measured).

Suggested contenders: SQLite (`rusqlite`), PostgreSQL (`postgresql_embedded` + `tokio-postgres`), SQLite or PostgreSQL with an H1 in-memory projection, and LadybugDB (`lbug`) as an H2 projection. Add Neo4j Community through `neo4rs` only if the user wants a server graph engine evaluated. Run nothing paid; all candidates are free to run locally.

## 8. Ranked comparison (input to the decision ticket, not a decision)

| Rank | Option | Best at | Main trade-off | Migration away |
|---|---|---|---|---|
| 1 | PostgreSQL as system of record (+ optional H1 projection) | All modes D1 to D3 on one engine; built-in cycle and path tracking; temporal keys; provenance as rows | Server process and packaging from day one; no graph language (AGE optional, SQL/PGQ reverted) | Moderate: SQL is mostly portable; `CYCLE`, `SEARCH` and range types are PostgreSQL-specific |
| 2 | SQLite as system of record (+ optional H1 projection) | D1 and same-host D2; smallest footprint; format promised to 2050 | One writer, same host; hand-written cycle and path tracking; hosted multi-writer means a move to a client/server engine | Low to moderate to PostgreSQL if the schema avoids SQLite-only typing |
| 3 | Relational record + LadybugDB (or DuckDB) projection (H2) | Native paths and closure in-process while provenance stays relational | Two engines, sync, C++ build; young fork | Low for the projection (it is rebuilt) |
| 4 | Neo4j Community (alone or as H4) | Richest path language, mature tooling | JVM server; Labs-only Rust driver; GPLv3 Community, clustering and online backup in Enterprise; reification for claims | High: Cypher rewritten as SQL, model re-flattened |
| 5 | PostgreSQL + Apache AGE | SQL and Cypher in one store | Open performance issues on MERGE and DELETE; release lag per PostgreSQL major | Moderate: drop the extension, keep the tables |
| 6 | LadybugDB alone | In-process graph engine | No storage-compatibility promise; one read-write process; concentrated maintainership; Q8 needs a second store | Moderate: `EXPORT DATABASE` to Parquet exists [V] |
| 7 | DuckDB (+DuckPGQ) | Analytics over the model; can `ATTACH` a SQLite file read-write [V] | OLAP engine for an OLTP-shaped write load [A]; one read-write process; DuckPGQ is research | Low |
| 8 | Oxigraph | Native statements about statements (RDF 1.2), standards export | Draft standard, feature-flagged; SPARQL paths; one read-write store | Moderate |
| 9 | MongoDB | Document storage of evidence | No path results; SSPL; server only | Moderate |

Ranks 1 and 2 are close. They swap if hosted multi-writer use (D3) is ruled out or deferred indefinitely, or if a single self-contained binary is a hard requirement. They are the same choice if the interface in section 6 is built and the SQL is kept portable.

## 9. Agreement and disagreement with the earlier SQLite recommendation

The earlier research is `docs/research/open-source/local-knowledge-stores-and-provenance.md`, read at `origin/research/local-knowledge-stores-and-provenance` @ `0f61f91a`.

Agreed, re-checked:
- SQLite facts: public domain, the format promise to 2050, `rusqlite` 0.43.0 with SQLite 3.55.0 bundled, recursive CTEs [V].
- Kùzu archived; CozoDB stalled since 2024-12-04; DuckPGQ self-described as research; SurrealDB not OSI open source (BSL, not re-read) [V].
- Keep the code-level graph in the engine and store derived claims (Joern lesson), and use validity ranges plus Glean-style ownership for versioning [V for sources, A for adoption]. That holds for every candidate here.

Disagreed or qualified:
- It did not consider PostgreSQL, or any mode beyond the local CLI. Against D2 and D3, SQLite's limits are verified, not assumed: "only one writer at a time", WAL "does not work over a network filesystem", and the SQLite authors' own advice to use a client/server engine when many writers cannot take turns [V].
- It treated the graph-engine field as empty after Kùzu's archive. LadybugDB is an active MIT fork with a Rust crate and a release on 2026-11-29 [V]. The fork it did name, Kineviz/bighorn, is now archived [V].
- "SQLite single-writer" was marked as an assumption there; it is now verified.
- It rated SQLite's weak graph queries as acceptable "at proof-of-concept scale". That is plausible for bounded queries at size S, but unmeasured for any engine (section 3.3), so it cannot settle the long-term question either way.

## 10. Reusable parts

- `rusqlite`, `tokio-postgres` or `sqlx`, `postgresql_embedded`, `lbug`, `duckdb`, `petgraph`, `ascent`, Oxigraph's RDF crates for export (versions in section 2) [V].
- PostgreSQL `CYCLE ... USING path` for Q1 and range types with `WITHOUT OVERLAPS` for validity [V].
- DuckDB `ATTACH ... (TYPE sqlite)` for ad-hoc analytics over a SQLite record without a second copy [V].
- LadybugDB `EXPORT DATABASE` (Parquet) and `IMPORT DATABASE` as the rebuild and migration path for a projection [V].

## 11. Licences

Public domain (SQLite); PostgreSQL Licence (PostgreSQL); MIT (rusqlite, LadybugDB, DuckDB, DuckPGQ, Turso, neo4rs, ascent); Apache-2.0 (Apache AGE, tokio-postgres, sqlx, MongoDB Rust driver, PGlite option); Apache-2.0 or MIT (Oxigraph, postgresql_embedded, petgraph); GPLv3 (Neo4j Community) and commercial (Neo4j Enterprise); SSPL v1 (MongoDB server); BSL 1.1 (Memgraph, SurrealDB); SSPL or AGPL-3.0 (FalkorDB). Running a GPLv3 server as a separate process from a proprietary Rust binary is commonly treated as no linking, but distributing it bundled brings GPL obligations for that server. This is not a legal opinion [A]. SSPL and BSL conflict with the open-source-first principle in `AGENTS.md`.

## 12. Limits and risks

- Every size and rate in section 1 is an assumption until the prototype runs.
- No candidate's performance at AppIntel's scale is published. The one independent path benchmark found shows every engine failing on deep constrained path enumeration [V].
- PostgreSQL feature churn: SQL/PGQ and `FOR PORTION OF` were both reverted in 2026 [V]; plan without them.
- LadybugDB's bus factor and lack of a storage-compatibility promise [V]. Apache AGE's open performance issues [V].
- Neo4j's own documentation was partly unreadable to the fetch tool (the edition table's check marks were lost), so the Community/Enterprise split beyond clustering and online backup is unverified.

## 13. Evidence links

Web pages read 2026-12-08: SQLite [lts](https://www.sqlite.org/lts.html), [wal](https://www.sqlite.org/wal.html), [whentouse](https://www.sqlite.org/whentouse.html), [lang_with](https://www.sqlite.org/lang_with.html); PostgreSQL [versioning](https://www.postgresql.org/support/versioning/), [queries-with](https://www.postgresql.org/docs/current/queries-with.html), [CREATE TABLE](https://www.postgresql.org/docs/current/sql-createtable.html), [SQL/PGQ revert](https://www.postgresql.org/message-id/E1x3f62-00000003sxF-0zQO@gemulon.postgresql.org); Neo4j [introduction](https://neo4j.com/docs/operations-manual/current/introduction/), [licensing](https://neo4j.com/licensing/), [requirements](https://neo4j.com/docs/operations-manual/current/installation/requirements/), [shortest paths](https://neo4j.com/docs/cypher-manual/current/patterns/shortest-paths/), [concepts](https://neo4j.com/docs/getting-started/graph-database/); LadybugDB [docs](https://docs.ladybugdb.com/), [concurrency](https://docs.ladybugdb.com/concurrency), [migrate](https://docs.ladybugdb.com/migrate), [files](https://docs.ladybugdb.com/developer-guide/files), [match](https://docs.ladybugdb.com/cypher/query-clauses/match); DuckDB 2.0 [storage](https://duckdb.org/docs/2.0/internals/storage.html), [concurrency](https://duckdb.org/docs/2.0/connect/concurrency.html), [with](https://duckdb.org/docs/2.0/sql/query_syntax/with.html), [sqlite](https://duckdb.org/docs/2.0/core_extensions/sqlite.html); [Oxigraph Store](https://docs.rs/oxigraph/latest/oxigraph/store/struct.Store.html); [MongoDB $graphLookup](https://www.mongodb.com/docs/manual/reference/operator/aggregation/graphLookup/); [RDF 1.2 Concepts](https://www.w3.org/TR/rdf12-concepts/); papers in section 3.3.

Repository files read through the GitHub contents API at the commits in section 2: LadybugDB `README.md`; `ladybug-rust/Cargo.toml`; `apache/age` README (via the GitHub page); `postgresql-embedded/README.md`; `pglite/README.md`; `turso/README.md`, `turso/COMPAT.md`; `neo4rs/README.md`, `neo4rs/lib/Cargo.toml`; `neo4j/LICENSE.txt`; `mongo/LICENSE-Community.txt`; Memgraph and FalkorDB `LICENSE`; `duckpgq-extension/README.md`; `rusqlite/Cargo.toml`, `libsqlite3-sys/sqlite3/sqlite3.h`; `postgres/src/include/parser/kwlist.h` at `a2d14299` and `2f094e7ac69`; `joern/changelog/4.0.0-flatgraph.md`. Apache AGE issues #2177, #2238, #2586.

## 14. Recommendation

Not a final choice: the decision is taken with the user in "Storage architecture: review the findings and decide".

1. Take ranks 1 to 3 into the decision: PostgreSQL record, SQLite record, and either with a graph projection (H1 in-memory or H2 LadybugDB). Drop MongoDB, Memgraph, FalkorDB, SurrealDB, Kùzu, Bighorn and CozoDB on licence or maintenance grounds [V].
2. Whatever is chosen: one system of record; the code-level graph stays in the analysis engine (H3); validity ranges plus ownership-based replacement; the workload-shaped interface, canonical export and contract tests from section 6.
3. Run the prototype in section 7 before the decision if the user wants performance evidence rather than structural argument. Without it, the ranking above rests on fit and verified limits only.
4. Decide explicitly whether hosted multi-writer use (D3) is in the long-term vision. It is the main factor separating ranks 1 and 2.

## 15. Remaining uncertainty

- Performance of every candidate on Q1 to Q8 at sizes S to L: unmeasured, and no published benchmark covers them.
- Whether the knowledge store must ever hold the code-level graph (section 1.1). If it must, the sizes grow a hundredfold or more, and in-process graph engines and H3 gain weight.
- Neo4j Community versus Enterprise feature split beyond clustering and online backup; Neo4j's support status for a Rust driver beyond the Labs crate.
- Why SQL/PGQ was reverted, and when it may return (discussion thread not read).
- LadybugDB's storage-version policy, governance, and the mismatch between `ladybug-rust/Cargo.toml` (0.18.0 at HEAD) and the crate on crates.io (0.23.1).
- DuckDB's Quack client/server protocol, TerminusDB and XTDB versioning, and Turso's MVCC were not examined beyond their documentation's headline statements.
- Startup time and packaging cost of a bundled PostgreSQL on user machines.
- Pacaci et al. (GRADES 2017) and the AGE-versus-Neo4j question remain unread or unanswered.
