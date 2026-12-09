---
status: accepted
date: 2026-12-09
decided-by: the user, on the evidence in docs/prototypes/storage-benchmark-results.md
ticket: "Storage architecture: review the findings and decide" (#24)
---

# PostgreSQL as the system of record, with a rebuildable in-memory graph projection

The Application Knowledge Model is stored in PostgreSQL in every deployment mode. The local CLI runs it as an embedded child process; self-hosted and hosted installs use an ordinary server. Graph workloads are served by an in-memory projection, built from PostgreSQL with petgraph's storage and hand-written traversals. The projection is never authoritative: it is rebuilt or updated incrementally from the record store after each commit. A benchmark of eight candidates on the defined workloads decided this, with every candidate's answers checked against a reference implementation:

- **PostgreSQL over SQLite.** Only PostgreSQL's write throughput grew with concurrent analyses (3.5 to 5 times from 1 to 8), and hosted multi-tenant use is in the long-term vision. SQLite was faster for a single user.
- **An in-process projection.** It ran 10 to 100 times faster than SQL on unbounded reachability, long path enumeration and cross-commit graph diffs. It rebuilds in about 0.3 s and updates in about 2 ms per commit at the largest size measured.

## Considered options

- **SQLite only.** Rejected: its write throughput stayed flat under concurrent analyses. A SQLite local mode beside PostgreSQL was also rejected, because it means a second SQL dialect for the life of the product.
- **Neo4j Community as projection.** Rejected:
  - slower than plain PostgreSQL on unbounded reachability at the largest size, and about 180 times slower than petgraph on cross-commit diffs;
  - needs a JVM server;
  - its only workable Rust driver is a pre-release.
- **LadybugDB as projection.** Rejected:
  - 5 to 30 times slower than petgraph at medium size;
  - ran out of its buffer pool at the largest size;
  - path-mode bug in 0.23.1;
  - its build script downloads an unverified native library.
- **PostgreSQL with Apache AGE, MongoDB, others.** Not benchmarked, on the earlier comparison (`docs/research/technical/storage-architecture-comparison.md`).

## Consequences

- **Versioning.** Each claim belongs to an immutable unit version, and each commit is a manifest of unit versions. This handles Git branches and merges without special cases. Manifests are stored as checkpoints plus first-parent deltas. The checkpoint policy is to be tuned: every 64 commits was too dense on long linear histories.
- **Engine-independent storage interface.** Storage sits behind a workload-shaped interface with engine-independent identities. A contract test suite and a reference implementation, carried over from the prototype, keep a later engine change to an adapter.
- **Projection memory.** About 45 MB per served snapshot at the largest size. Hosted use needs an eviction policy for branch heads, which belongs in the architecture.
- **Statistics after bulk writes.** PostgreSQL must refresh statistics after bulk writes. Without it, plans depended on autovacuum timing.
- **Code graphs stay in their engines.** Joern and Graphify keep their own graph artifacts. AppIntel imports only the entities, relations, derived flows and evidence it needs.
