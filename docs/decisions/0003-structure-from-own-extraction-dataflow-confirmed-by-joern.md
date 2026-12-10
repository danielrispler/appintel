---
status: accepted
date: 2026-12-09
decided-by: the user, in "Static-analysis substrate and the Rust boundary" (#15)
---

# Structure comes from our own tree-sitter extraction; Joern confirms specific flows on demand

AppIntel needs two kinds of code facts. **Structural facts** are definitions, imports, calls and framework patterns such as routes, ORM models, outbound clients and configuration reads. **Dataflow facts** say that a value from a source reaches a sink. The two come from different places.

## Decision

1. **Structural facts come from AppIntel's own extraction in Rust, using tree-sitter.** ast-grep rules are used where a pattern is easier to state as a rule than as tree-walking code. Per-framework patterns are ours to write.
2. **Joern confirms specific candidate flows on demand. It does not sweep.**
   - Queries are fixed, parameterised templates. No free-form query code reaches Joern, whether written by a person or the model.
   - Each query is bounded by a call depth of 4 and a path limit of 20 steps.
   - The PoC makes dataflow claims for JavaScript, TypeScript and Go. For Go, the known gap (values placed in a map literal before serialisation) is recorded as a coverage limit on every Go flow result.
   - The PoC makes no dataflow claims for C# or Ruby.
   - The code property graph is built once per set of unit versions and kept as an engine artifact. Results are normalised to path, line and column. Joern node ids are never stored.
3. **We do not rebuild semantic analysis that an existing engine provides.** No dataflow engine or type resolver of our own. If structural extraction needs type resolution that tree-sitter cannot give, the gap is met by an engine, not by new code in the core.
4. **Optional engines, not dependencies.**
   - **SCIP** indexers stay optional until their framework coverage, operating cost and sandbox needs are understood. Some indexers execute the analysed project's build.
   - **Graphify** is an optional cross-check of structural facts.
   - **Opengrep** is not in the PoC.
5. **Every engine runs as an external process behind an adapter.** The adapter owns:
   - a pinned version;
   - timeouts and resource limits;
   - normalisation of input and output;
   - detection of failed responses. For example, Joern's server mode reports success on compilation errors.

   Engine output enters the Application Knowledge Model as evidence of origin static observation, with the engine and its version recorded.
6. **The Rust core owns** the knowledge model, storage and graph projection, orchestration, structural extraction, the Claude client, the shared tool layer, requirement evaluation and reports. Rust remains the right language for the core: the parts that need deep semantic analysis live in external engines either way, and tree-sitter, petgraph and PostgreSQL all have mature Rust bindings.
7. **Code graphs stay in their engines' artifacts** (decision 0001). Only relevant entities, relations, flows and their evidence are imported.

This replaces the user's earlier preference, recorded on the map on 2026-12-08, for Graphify as the source of broad structure. The measurement below changed it.

## Amendment, 2026-12-09 ("Verification and evidence", #48)

- **The depth bounds in rule 2 are defaults, not architecture.** The call depth of 4 and the 20-step path limit are configurable. Every Joern result records the actual depth, path limit, languages and files it covered.
- **What a Joern result establishes.** A flow is possible under Joern's analysis model. It does not establish a feasible execution path.

## Evidence and its limits

Evidence:
- `docs/research/technical/graphify-versus-direct-tree-sitter.md` (#42);
- `docs/research/technical/joern-on-representative-repositories.md` (#45).

Neither result is extrapolated to languages or frameworks it did not measure.

- **Graphify against direct extraction.**
  - The sample was 26 hand-checked files and 12 held-out files, in TypeScript, Go and Python only.
  - One annotator built the reference, seeded from both tools' output, so facts both tools miss may be under-counted.
  - Graphify was ahead on Go calls. Java and C# were not measured, and Graphify may lead there too.
  - Neither route resolves calls through injected services, such as Angular's `inject()`: 13 of 28 TypeScript calls in the main sample.
- **Joern.**
  - 29 hand-labelled personal-data flows in Juice Shop and four OpenTelemetry demo services: 21 found by targeted queries.
  - Python, Java and Rust dataflow were not measured.
  - Cross-service flows are out of Joern's reach. They come from AppIntel's own model.

## Consequences

- Per-framework extraction rules are a standing maintenance cost of ours.
- Joern adds a Java runtime and up to about 2 GB of memory per code property graph. Building one took 2 to 12 s on the measured services.
- Languages beyond JavaScript, TypeScript and Go get structural facts only, until a measurement shows an engine's dataflow is good enough for them.
- Language and framework depth for the PoC is still to be chosen (map: "Not yet specified"). *Since decided: decision 0010.*

## Considered options

- **Graphify as the primary structural source.** Rejected. It drops TypeScript imports, keeps one location per caller and callee pair, and its identities change between releases.
- **Joern as a bulk sweeper of personal-data flows.** Rejected. At most half of the swept flows checked by hand were real.
- **A Joern-only substrate, with structure read from its code property graph.** Rejected. It puts the JVM and Joern's identities on every query path, and its language coverage is uneven.
- **SCIP as a required source of resolved symbols.** Deferred, for the reasons in rule 4.

## Amended by decision 0014 (2026-12-10)

**Reopened for the TypeScript substrate and the dataflow engine.** Go leaves the PoC.

Findings verified in `docs/reviews/2026-12-10-audit-assessment.md` §2–3:
- the Joern evidence has no Next.js, TSX, Prisma or Drizzle code, no negative pairs, and one cross-file found flow;
- its targeted queries matched the shortest path over many source nodes and let values pass through unmodelled calls, including hashing;
- module resolution (tsconfig `paths`, re-exports) was never planned;
- type-dependent facts have no permitted route, because SCIP needs `npm install`;
- Opengrep was dropped without a recorded reason;
- the extraction headline omits held-out precision;
- the "server mode" example and "up to about 2 GB" are superseded by decision 0008's script mode and the measured 1.2–6.2 GB in targeted mode.

Decided with the owner after E1 and E2 (#75, #76) in #80. Mature engines and complementary combinations are preferred over our own semantic or dataflow engine.

## Amended by decision 0015 (2026-12-10)

[Decision 0015](0015-provisional-stack-and-build-first.md) selects Oxc as the TypeScript substrate and replaces Joern with Opengrep for dataflow confirmation. Joern remains an optional engine behind the adapter.
A trace anchored at both endpoints is a deterministic engine observation that raises a candidate flow’s standing. It cannot verify the flow on its own. An unconfirmed flow remains unknown.
