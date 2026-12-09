# Adding a projection backend

For the agents adding `pg+ladybug` (LadybugDB, `lbug` crate) and `pg+neo4j` (Neo4j Community over Bolt). The PostgreSQL side, the harness and the reference are done; a projection is one file.

## What to implement

1. Fill in the skeleton in `src/backends/ladybug_proj.rs` or `src/backends/neo4j_proj.rs`. It is a `Projection` (trait in `src/store.rs`). Every method has a doc comment; the reference implementation (`src/reference.rs`) is the definition of the expected answer. The in-process petgraph version (`src/backends/petgraph_proj.rs`) is a worked example of every method.
2. Make `new_projection()` in that file return your struct instead of the error.
3. Add the driver crate to `Cargo.toml` as an optional dependency and list it under the existing `ladybug` or `neo4j` feature (`ladybug = ["pg", "dep:lbug"]`). Keep the backend compiling without the feature: guard driver code with `#[cfg(feature = "ladybug")]`.
4. Nothing else changes. `backends::projected::ProjectedStore` already routes the graph steps to the projection and fetches evidence from PostgreSQL, the harness already knows the names `pg+ladybug` and `pg+neo4j`, and `make_store` already builds them.

Semantics that the reference checks (a mismatch fails the run):

- An edge is a relation claim (object not null). `build` receives all of them, any status; traversals skip `retracted` edges, but `edges()`, `category_reachable_edges()` and `set_status` must keep them.
- `paths`: simple paths (no entity twice, the start included), 1 to `max_hops` edges, every path that ends at a node of kind `external_host`. Traversal continues through hosts. Return claim ids, one vector per path. Parallel edges (two claims between the same nodes) are different paths. Cypher's default relationship-uniqueness (trail) is not enough: add a node-uniqueness condition. Honour `deadline` by returning `backends::Timeout`.
- `leaks`: per (category, host) the BFS distance and one valid shortest path; the harness validates the path, not its identity.
- `downstream(seeds, k)`: seeds included even if they have no edge.
- `within(e, 2)`: undirected, non-retracted edges, `e` included.
- `apply_delta(removed, added)`: removed are claim ids. After the W2 pools the harness compares `edges()` and `leaks()` with a full rebuild.
- Data and binaries stay under `prototypes/storage-bench/data/` and `.tools/`. A server binds to localhost on a free port. Report `disk_bytes()` for an on-disk projection and the server pid if its memory should be summed (extend `ProjectedStore::server_pids` if needed).

## How to run the correctness check for one candidate

```
cd prototypes/storage-bench
cargo build --release --features ladybug          # or: --features neo4j
./target/release/storage-bench run --size S --candidates pg+ladybug --label check --skip-d2 --skip-d3 --iters 5 --warmup 1
```

The run prints `MISMATCH ...` lines for any failing check and writes `results/S-synthetic-check.json`; `candidates["pg+ladybug"].correctness` must show `"passed": true`. Delete that file afterwards (it is a dev run). For the measured run use the same command without `--label check --iters 5 --warmup 1 --skip-*`, sizes S then M. To see that the check bites, break one answer on purpose (for example drop the last path in `paths`) and confirm the run reports a mismatch.

## What to record in NOTES.md

Bulk path used (COPY FROM file, `UNWIND` batches, `neo4j-admin import`), download and start time, heap and page-cache settings, path-semantics workarounds, recursion or hop limits, anything that leaked through the trait.
