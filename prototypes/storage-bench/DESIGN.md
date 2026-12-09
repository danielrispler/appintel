# Storage benchmark: design

Throwaway prototype for the ticket "Storage measurement prototype: five candidates on the defined workloads" (#41). It is not product code and nothing here is a product decision. Workload ids (Q1 to Q8, W1 to W4, D1 to D3) come from `docs/research/technical/storage-architecture-comparison.md`, section 1.

## Candidates

| Id | System of record | Graph queries served by |
|---|---|---|
| `sqlite` | SQLite (`rusqlite`, bundled) | SQLite recursive CTEs |
| `pg` | PostgreSQL (`postgresql_embedded`, child process) | PostgreSQL recursive CTEs |
| `pg+petgraph` | PostgreSQL | In-process petgraph projection |
| `pg+ladybug` | PostgreSQL | LadybugDB projection (`lbug` crate) |
| `pg+neo4j` | PostgreSQL | Neo4j Community projection (Bolt) |

A projection is a rebuildable copy of one snapshot's relation graph. It is never written to directly and holds no evidence. `sqlite+petgraph` is added only if it costs under about 50 lines, because the petgraph builder reads from any record store.

## Fairness rules

- One generated dataset per size and seed, loaded into every candidate from the same in-memory rows.
- One trait, `Store`, with workload-shaped operations. Every candidate implements every operation. The harness calls only the trait.
- **Correctness before timing.** Each operation returns a canonical result (sorted rows). The harness hashes it and compares all candidates against a plain-Rust reference implementation over the in-memory rows. A mismatch fails the run. Timings from a run with a mismatch are not reported.
- Same indexes on SQLite and PostgreSQL. Each candidate may use its idiomatic bulk path (`COPY`, batched `UNWIND`, `COPY FROM` file). Record which.
- Durability stays on: SQLite `journal_mode=WAL, synchronous=NORMAL`; PostgreSQL `fsync=on, synchronous_commit=on`. Memory settings are written into the results (`shared_buffers`, SQLite cache, Neo4j heap and page cache).
- Query parameters come from a seeded list, the same for every candidate.
- Warm timings: 5 warm-up calls, then at least 30 measured calls per operation; report p50, p95, max. Cold start (open the store, first query) is reported separately.
- All servers bind to localhost on a free port and keep data under `data/`. Nothing is installed system-wide: PostgreSQL binaries come from `postgresql_embedded`; a JDK and Neo4j Community come as tarballs under `.tools/`.

## Data model used by the benchmark (an assumption, not the knowledge-model decision)

Relational, identical in SQLite and PostgreSQL:

- `repo(id, name)`
- `commit(id, repo_id, sha)`, `commit_parent(commit_id, parent_id, ord)`: a DAG with branches and merges.
- `unit(id, repo_id, kind, path)`: an analysis unit. `kind` is `file` or `flow` (a derived unit whose inputs are several files).
- `unit_version(id, unit_id, content_hash)`: one row per distinct content of a unit.
- `commit_unit(commit_id, unit_version_id)`: the manifest. Which unit versions make up a commit.
- `entity(id, repo_id, kind, key)`: stable identity. Kinds: data_category, field, datastore, function, endpoint, queue, service, external_host, environment, deployment.
- `claim(id, key, unit_version_id, run_id, subject_id, predicate, object_id, value, status, confidence)`: every relation is a claim. `key` is a stable hash of (subject, predicate, object or value), so the same statement has the same key in every unit version and run. `object_id` is null for attribute claims.
- `claim_link(src_claim_id, kind, dst_claim_id)`: claims about claims (`contradicts`, `supersedes`, `verified_by`).
- `claim_status_history(claim_id, at, old_status, new_status, actor)`
- `evidence(id, claim_id, kind, path, line_start, line_end, blob_id)`
- `requirement(id, key)`, `requirement_claim(requirement_id, claim_id, role)`
- `run(id, repo_id, commit_id, started_at, tool_versions)`, `llm_call(id, run_id, model, tokens_in, tokens_out, cost, ms)`, `blob(id, bytes)`

### Versioning: content-addressed unit versions plus a manifest per commit

Validity ranges (valid from commit X to commit Y) assume a linear history and are not used. Instead, as Git does for trees:

- A claim belongs to one unit version. A unit version is immutable.
- A commit is a set of unit versions. Two commits on any branch that contain the same file content share the same unit version and its claims.
- "At commit C" means `claim JOIN commit_unit USING (unit_version_id) WHERE commit_id = C`.
- A merge commit is an ordinary manifest. No special case.
- A snapshot is a set of commits, one per repository, so cross-repository flows can be queried.
- A `flow` unit's content hash is the hash of its input unit versions, so it changes when any input changes.

The manifest costs commits times units rows. The harness reports its size and share of the store, and computes (without implementing) the size of the alternative: a delta per commit against its first parent.

## Datasets

Synthetic, seeded, three sizes. Targets, not exact:

| | S | M | L |
|---|---|---|---|
| Repositories | 1 | 3 | 10 |
| Services | 5 | 30 | 150 |
| File units | 500 | 5,000 | 50,000 |
| Flow units | 200 | 2,000 | 20,000 |
| Entities | 5k | 50k | 500k |
| Relation claims at one commit | 30k | 300k | 3M |
| Attribute claims at one commit | 10k | 100k | 1M |
| Evidence per claim | 1 to 4, mean 2 | same | same |
| Commits | 100 | 1,000 | 1,000 |
| File units changed per commit | about 1% | about 1% | about 1% |

Topology. Edges point the way data flows: data_category → field → function → function … → endpoint, queue or external_host; queue → function in another service, sometimes another repository. Function-to-function edges are mostly forward within a service with about 5% back edges, so cycles exist. Tune fan-out so Q1 at 8 hops on M returns between 10² and 10⁵ paths; report the path count at every hop limit. Several languages per service mix, environments and deployments as entities with `deployed_in` claims. About 2% of relation claims have a contradicting claim. About 5% are `retracted`.

History. A commit DAG per repository: a main line, short feature branches (1 to 10 commits) merged back with two-parent merge commits, and at least two long-lived branches. A changed file unit gets a new unit version whose claims are mostly the same keys with a few added and removed. Flow units that pass through a changed file get a new version.

Real, dataset `R`. Loaded from `data/real/<repo>/`, produced by the real-repository measurement (separate work):

- `commits.jsonl`: one object per line, parents before children: `{"sha": "...", "parents": ["..."], "files": ["path", ...]}`, where `files` is the diff against the first parent.
- `nodes.jsonl`: `{"id": "...", "kind": "...", "file": "path"}`
- `edges.jsonl`: `{"src": "...", "dst": "...", "rel": "...", "file": "path"}`

The loader uses the real graph as the relation claims at the last commit, owned by the unit of `file`, and the real commit DAG and changed-file lists to drive history. Content changes are simulated (same claims, new unit version), because the graph exists only for the last commit. Claims, evidence and requirements on top are synthetic. Say so in the results.

## Operations

Reads take a snapshot (a list of commit ids, one per repository).

| Op | Meaning | Notes |
|---|---|---|
| `q1_paths(category, max_hops, snapshot)` | Every simple path (no repeated entity) from a data category to an external host, at most `max_hops` edges, over relation claims whose status is not `retracted`; each edge returns claim id, status and its evidence locators | Sweep `max_hops` 2 to 12. Stop a sweep for a candidate once one call passes 60 s and record that |
| `q1_reach(category, max_hops, snapshot)` | The set of external hosts reachable, without paths | Same sweep |
| `q2_flow_diff(a, b)` | Flow claims (by key) present at snapshot a and not b, and the reverse, with status | Run for parent and child, for two branch heads, and for a merge commit against each parent |
| `q2_edge_diff(a, b)` | Relation-claim keys that differ between a and b, restricted to edges reachable from any data category at either snapshot | |
| `q3_requirement(req, snapshot)` | Claims for a requirement with status, evidence, and any claim linked by `contradicts` or `supersedes` | |
| `q4_affected(path, snapshot)` | Evidence at that path → claims → entities → everything downstream within 6 hops → requirements touched | |
| `q5_any_leak(snapshot)` | Does any data category reach any external host; the set of (category, host) pairs; one shortest path per pair | Unbounded, cycle-safe |
| `q6_neighbourhood(entity, snapshot)` | All claims and evidence within 2 hops of an entity | |
| `q6_export(snapshot)` | Every claim and evidence row at the snapshot in canonical order, streamed | Report rows per second |
| `q7_run_diff(run1, run2)` | Claim keys and statuses that differ between two runs at the same commit | |
| `q8_runs(repo)` | Runs with summed tokens, cost and duration | |
| `q8_blob(evidence_id)` | The stored tool output behind an evidence item | |
| `w1_bulk_load(dataset)` | Load everything | Report rows per second and time to usable (including indexes and statistics) |
| `w2_commit(commit, changed unit versions)` | One transaction: new unit versions, their claims and evidence, the manifest for the new commit | At 1% and 10% of file units changed. Include a commit on a branch and a merge commit |
| `w3_status(claim, new_status)` | Update with a history row | |
| `w4_append(run, llm_calls, blob)` | Operational append, blobs from 1 KB to 10 MB | |

Projection candidates answer `q1`, `q5`, the traversal step of `q4`, and the graph step of `q6_neighbourhood` and `q2_edge_diff` from the projection, then fetch evidence from PostgreSQL by claim id. Everything else goes to PostgreSQL. Additional projection measurements:

- Full build of one snapshot from PostgreSQL: time, memory, disk.
- Incremental update after `w2_commit`: time, and a check that the result equals a full rebuild.
- Cost of a graph query at a commit that has no projection (build on demand, or fall back to PostgreSQL). `q2_edge_diff` between two arbitrary commits exercises this.
- Staleness window: time between the PostgreSQL commit and the projection answering correctly.

## Concurrency

- **D2**: one writer runs `w2_commit` in a loop; 4 readers run a mix of `q3`, `q1_paths` at 6 hops and `q6_neighbourhood`. Report reader p50 and p95 against the idle baseline, writer throughput, and any busy or conflict errors. For SQLite and LadybugDB also test a reader in a second OS process.
- **D3**: 1, 2, 4 and 8 concurrent analyses, each running `w2_commit` on a different repository, with 8 readers. Report total commits per second, reader p95 and errors.

## Resources

- Resident memory: the harness process plus every server process (sum over the PostgreSQL and Neo4j process trees), sampled after load, after the query phase, and at peak.
- Disk: bytes under each engine's data directory after load and after the history is written; SQLite and PostgreSQL also by table and index.
- Cold start: start the engine and answer one `q3`.
- Binary or distribution size per engine.

## Implementation complexity

Per candidate: lines of Rust and of query text per operation (count mechanically), dependencies added, build time from clean, and a short list of what leaked through the trait (path semantics, ordering, type quirks, transaction and process-model limits, anything that needed a workaround). Record the workarounds as they happen.

## Output

- `results/<size>-<dataset>.json`: every measurement with machine, versions, settings and seed.
- `results/summary.md`: generated tables.
- Raw logs under `results/raw/` (not tracked).

## Layout

```
prototypes/storage-bench/
  DESIGN.md
  Cargo.toml            one crate; each engine behind a cargo feature
  src/model.rs          rows and canonical result types
  src/gen.rs            synthetic generator
  src/real.rs           loader for dataset R
  src/reference.rs      plain-Rust reference answers
  src/store.rs          the Store trait
  src/harness.rs        timing, concurrency, resource sampling, reports
  src/backends/{sqlite,pg,petgraph_proj,ladybug_proj,neo4j_proj}.rs
  realdata/             scripts that produce data/real/ (outputs not tracked)
```
