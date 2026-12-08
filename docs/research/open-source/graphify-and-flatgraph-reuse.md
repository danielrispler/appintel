Status: draft
Date: 2026-12-08
Ticket: [#22 Graphify and Joern's flatgraph: reusing an existing code graph](https://github.com/danielrispler/appintel/issues/22)

# Graphify and Joern's flatgraph: reusing an existing code graph

Marks used below: **[V]** verified in source or through the GitHub API (path or command given), **[VC]** vendor claim (the project's own docs, not tested), **[A]** assumption or inference of this document, **[P]** proposal. Nothing from any cloned repository was built, installed or run. The only thing executed against a clone was a standard-library JSON read of one sample `graph.json` data file (section 4.4).

## Short answer

**Yes, the application-understanding layer can reuse both graphs, and no new graph engine is needed in any of the options. What neither graph can hold is AppIntel's own claims, evidence and their status over commits.** That part has to live somewhere AppIntel owns, whatever the storage choice.

- **Graphify** (Apache-2.0, Python, very active, pre-1.0) is a deterministic tree-sitter extractor for about 40 languages plus SQL, YAML and JSON config, followed by an optional LLM pass over docs, papers and images only. It writes one NetworkX node-link file, `graphify-out/graph.json`, and queries it in memory (BFS/DFS keyword search, paths, reverse "affected" walks) through a CLI and an MCP server. It has no dataflow, no taint and no query language. Its node IDs are lossy normalised strings that change when the extractor changes, and its locations are start lines only. [V, section 4]
- **flatgraph** is Joern's in-memory columnar graph. A built CPG is saved as one `cpg.bin` file (16-byte header, zstd-compressed column blocks, a JSON manifest at the end) and can be reopened without rebuilding. The format is simple enough that a third-party Rust reader already exists. Node identity is `(kind, sequence number)`, valid only inside one graph file, so nothing outside Joern can hold a stable reference to a Joern node. Joern has overlays, but no incremental update from source changes. [V, section 5]
- **They complement each other.** Graphify is broad and shallow: many languages, SQL, config, docs, cross-file imports and calls, cheap incremental rebuilds. Joern is narrow and deep: AST, CFG, PDG and interprocedural dataflow, one language per CPG, a JVM, full rebuilds. The only join key they share is **repository-relative file path plus line**, with names as a cross-check. Graphify gives start lines only, so the join is approximate and must be measured. [V for the fields; A for the match quality]
- **Overlap with AppIntel's planned layers is at the code-structure level only.** Neither graph models services, datastores, actors, personal-data categories, cross-service flows, runtime observations, or claims with epistemic status, contradictions and validity per commit. [V by schema reading, section 6]
- **Options:** (a) query both engines on demand from cached per-commit artifacts and store only claims and evidence, keyed by file, line range and commit, with engine handles kept only as hints; (b) import selected projections of their graphs into our store; (c) adopt one of them as the primary graph. Section 8 gives the costs. The evidence read here works against (c) for either engine. It does not decide between (a) and (b), and it does not settle which store holds the claims. That decision belongs to the storage-architecture ticket.

## 1. Question

Can AppIntel's application-understanding layer reuse an existing code graph instead of building another one? What does Graphify actually implement? How does Joern's flatgraph store and expose its graph? Can either be queried in place without copying its data into our own store? Do the two complement each other? (Ticket #22.)

## 2. Alternatives considered

| Option | Meaning | Section |
|---|---|---|
| (a) On-demand engines + own claim store | Keep each engine's artifact per commit, query it when needed, persist only AppIntel claims and evidence | 8.1 |
| (b) Import into own store | Copy (a projection of) engine nodes and edges into AppIntel's store | 8.2 |
| (c1) Graphify as primary graph | Extend `graph.json` and its node/edge records with claims | 8.3 |
| (c2) Joern CPG as primary graph | Store claims as nodes in the CPG (e.g. `TAG`, `FINDING`) | 8.3 |
| Build a new graph engine | Not proposed by anyone. None of the options above needs one | n/a |

## 3. Repositories and versions read

Shallow clones in `/private/tmp/claude-501/-Users-danielrispler-work-appintel/49a4c2c5-24ed-4093-85d5-4f44dd4cf0f8/scratchpad/research/graphify-and-flatgraph-reuse/`, read 2026-12-08.

| Repo | Commit read | Commit date | Release / version | License |
|---|---|---|---|---|
| Graphify-Labs/graphify | `b2d70c5cfb1c125f26d323da933844a23802487d` | 2026-12-07 | v0.9.128 (PyPI name `graphifyy`, `pyproject.toml`) | Apache-2.0, with earlier contributions under MIT (`LICENSE`, `LICENSE-MIT`, `NOTICE`) [V] |
| joernio/flatgraph | `79159aa8a9e9e5ae86cc1b1ed9b06df27537333d` | 2026-12-03 | latest tag v0.1.36 (no GitHub releases) | Apache-2.0 (`LICENSE`, GitHub API) [V] |
| joernio/joern | `02a81c27cff9c655998d3dccb520dc500f38c4e2` | 2026-12-08 | `cpgVersion = "1.7.79"` (`build.sbt:1`) | Apache-2.0 [V] |
| ShiftLeftSecurity/codepropertygraph | `7f89a05a4bb7128eb10e1db9059b3c4b7d7ba9fd` | 2026-12-04 | `flatgraphVersion = "0.1.36"` (`build.sbt:4`) | Apache-2.0 (GitHub API) [V] |

Notes:
- The Graphify URL in the ticket resolves. The repository is what the ticket assumes: a code-to-knowledge-graph tool. Its default branch is `v8` (GitHub API). [V]
- `joernio/codepropertygraph` does not exist (HTTP 404). The CPG schema lives at `ShiftLeftSecurity/codepropertygraph`, which is what Joern depends on. [V]
- The Joern commit is the same one the earlier engine research read (`code-property-graph-engines.md`), so the two documents describe the same code.

## 4. Graphify: what it implements

### 4.1 Pipeline and build

- Pipeline: `detect() → extract() → build() → cluster() → analyze helpers → report.generate() → export.to_*()`. Stages exchange plain dicts and NetworkX graphs (`ARCHITECTURE.md:5-11`). `tests/test_architecture_doc.py` imports every symbol in the module table, so the table is kept in step with the code (`ARCHITECTURE.md:29`). [V]
- The package is large: about 119k lines of Python under `graphify/` (`wc -l`). `extract.py` (15.4k) and `extractors/engine.py` (15.6k) do the work. [V]
- **Pass 1, code, is deterministic and local.** It parses with tree-sitter (25 grammar packages pinned in `pyproject.toml:28-53`) plus built-in parsers for a few languages. A cross-file resolution step runs afterwards (`extractors/resolution.py`, `symbol_resolution.py`, per-language `*_dispatch.py`). [V]
- **Pass 3, LLM, only reads docs, papers and images.** `semantic_files = doc_files + paper_files + image_files` (`cli.py:5008`). Code files are never sent to the model in the normal pipeline (`docs/how-it-works.md:10`). [V] Inside the skill, the LLM work is done by the host assistant's subagents. From the CLI, `--backend` selects a provider: claude, kimi, ollama, gemini, openai, deepseek or bedrock (`llm.py:143-243`). [V] The skill also has the host LLM name each community (`skill.md:570`). [V]
- **Spend risk.** When docs are present and no `--backend` is given, the CLI auto-detects a backend (`cli.py:5141-5160`). `--code-only` (`cli.py:4724`, `5013-5022`) or `GRAPHIFY_BACKEND=none` (`cli.py:5143-5157`) forces local AST only. AppIntel would need one of the two to keep the no-spend rule. [V]
- Prompt-injection handling in the LLM pass: each file is wrapped in an `<untrusted_source>` block and the prompt says not to follow instructions inside it (`llm.py:38`, `565-575`). [V for the mechanism; its effectiveness is unknown]
- Languages: the docs claim "about 40". Optional extras add SQL, Pascal, Terraform, OCaml and others (`docs/how-it-works.md:8`, `pyproject.toml:114-144`). [VC for the count] All five AppIntel target languages (TS/JS, Python, Go, Java, Rust) have grammars pinned as core dependencies. [V]

### 4.2 Node and edge schema

- Required node fields: `id`, `label`, `file_type`, `source_file`. `file_type` is one of `code, document, paper, image, rationale, concept`. Required edge fields: `source`, `target`, `relation`, `confidence`, `source_file`. Confidence is one of `EXTRACTED, INFERRED, AMBIGUOUS` (`validate.py:4-7`). [V]
- Optional fields seen in the extractor: node `type`, node `metadata` (`namespace`, `scope_chain`, `kind`, `signature`, `type_path`), and edge `context`, `weight`, `metadata`, `confidence_score` (`extractors/engine.py:9744-9784`, `docs/how-it-works.md:94-102`). There is no fixed node-kind enum for code. A function is recognisable mainly from its label, e.g. `name()` (`engine.py:7081`). [V]
- Relations are free-form verb strings. In source I counted `calls`, `references`, `imports`, `imports_from`, `contains`, `inherits`, `implements`, `extends`, `indirect_call`, `method`, `uses`, `instantiates`, `re_exports`, `depends_on`, `rationale_for`, `cites`, `requires_env` and others (grep over `graphify/`). SQL adds `references` (foreign keys), `reads_from`, `writes_to`, `triggers`, `executes` and `indexes` (`extractors/sql.py:620-1349`). The LLM pass can add any verb, e.g. `semantically_similar_to`. Hyperedges (3+ nodes) are kept in `G.graph["hyperedges"]`. [V]
- Edge direction: `graph.json` is written `"directed": false`, but arc order carries the direction. A plain `node_link_graph()` load loses it, and older files use `_src` / `_tgt` markers instead (`ARCHITECTURE.md:402-406`). A non-Python reader must apply the same rule. [V]

### 4.3 Identity and provenance

- **IDs are normalised, lossy strings.** `normalize_id` casefolds, applies NFKC and turns every run of non-word characters into `_` (`ids.py:66-115`). A symbol ID is the file path without its extension plus the symbol name (`ids.py:214-254`). Collisions get a 12-hex SHA-1 salt (`ids.py:118-121`, `DeclIdRegistry`). Two consequences follow. An ID cannot be turned back into a path or a qualified name: in the sample graph, `analyze.py` `_node_community_map` becomes `analyze_node_community_map`. And an ID depends on extractor rules. [V]
- **IDs change across Graphify versions.** The AST cache schema is at 65 (`cache.py:44`), and `ARCHITECTURE.md` says several times that a schema change means "Existing persisted graphs ... with old IDs require a full code rebuild" (e.g. `ARCHITECTURE.md:294-297`, `335-342`). Inference [A]: a Graphify node ID is not stable enough to store as a long-lived foreign key.
- **Location is a start line only.** `source_location` is `f"L{line}"` everywhere (`engine.py:41-46`, `9744-9765`, `sql.py:611-625`). No column, no end line, no byte range. Some nodes have `source_location: ""`, for example name-only stubs for references that could not be resolved (`sql.py:627-649`). [V]
- **Provenance per record** is `source_file`, `source_location` and `confidence` (plus `confidence_score` on INFERRED). When the same edge is found more than once, Graphify keeps the highest-confidence copy and lists the others in `also_seen` (`docs/how-it-works.md:100`). It does not keep competing claims side by side. **Per graph**, `graph.json` records `schema_version` (= 1, `export.py:202`), `graphify_version` and `built_at_commit` (`export.py:622-631`). [V] There is no record of which run or tool version produced each fact. [V by reading; A that nothing else carries it]

### 4.4 Persistence, incremental updates, query

- **Persistence.** The graph is `graphify-out/graph.json` (output directory overridable with `GRAPHIFY_OUT`, `paths.py:3-49`, `584-590`). Each build writes the whole file atomically (`export.py:632-637`). Beside it sit a per-file cache (`graphify-out/cache/`, AST entries namespaced by package version, schema and grammar versions, `cache.py:26-44`), a manifest, and a report. Optional exports: HTML, Obsidian, SVG, GraphML, Cypher, wiki, and a push to Neo4j or FalkorDB (`exporters/graphdb.py:30-49`, `pyproject.toml:75-76`). [V] Reading one sample (`worked/mixed-corpus/graph.json`) showed top-level keys `directed, multigraph, graph, nodes, links`, with the node and edge fields above. That sample predates `schema_version`. [V]
- **Incremental.** Files are fingerprinted by SHA-256, and unchanged files are skipped (`docs/how-it-works.md:77-79`). `update`, `watch` and git `hook` commands exist (CLI command list in `cli.py`). The graph is then re-merged and rewritten. Only the latest state is kept. Two graph files can be compared with `analyze.graph_diff(G_old, G_new)` (`ARCHITECTURE.md:37`). There is no history of versions. [V]
- **Query.** `serve.py` loads `graph.json` into an in-memory NetworkX graph, reloading when the file's mtime or size changes (`serve.py:177-202`). It exposes MCP tools: `query_graph` (keyword-seeded BFS/DFS with a token budget), `affected`, `get_node`, `get_section`, `get_neighbors`, `get_community`, `god_nodes`, `graph_stats`, `shortest_path`, `import_cycles` and PR triage tools (`serve.py:3396-3581`). Transports are stdio and HTTP; HTTP defaults to `127.0.0.1:8080`, and the code comments say to set an api_key when the server is exposed (`serve.py:4295-4312`). There is no query language. The CLI prints text, with `--json` only for `god-nodes`, `cycles` and `diagnose` (`cli.py:2534-2614`, `3136-3163`). [V]
- **Visualisation.** Interactive HTML, a Mermaid "call-flow architecture" page built from community-level edges (`callflow_html.py:1-18`), an Obsidian vault and a wiki. [V]
- **What it does not do.** No dataflow or taint (grep for `taint`/`dataflow` finds nothing relevant). No HTTP route or endpoint model. OpenAPI files are deliberately skipped (`extractors/yaml_config.py:11`, `149`). Kubernetes and Compose YAML become key-structure nodes only (`yaml_config.py:1-14`, `80-91`), not services. `scip_ingest.py` is "a skeleton ... Not wired to the CLI" (`scip_ingest.py:1-8`). [V]

### 4.5 Reuse modes, dependencies, maintenance

- As a library: `from graphify.extract import extract; extract(paths, root=...)` returns `{nodes, edges}` (`ARCHITECTURE.md:64-76`). As a CLI: `graphify extract <root> --code-only` writes `graph.json`. As a service: `graphify-mcp` (`pyproject.toml:147-149`). [V]
- From a Rust core [P]: run the CLI as a subprocess per commit and read `graph.json` with serde, honouring the arc-direction rule. Driving the MCP server is possible but returns text for LLMs. Embedding Python through PyO3 would bring the whole Python runtime into our process.
- Dependencies: Python `>=3.11.5,<3.15`, networkx, numpy, rapidfuzz, pyyaml, tree-sitter 0.25 plus the grammar wheels. LLM SDKs, Neo4j, MCP and other extras are optional (`pyproject.toml:13-145`). [V]
- Maintenance: created 2026-04-03. The GitHub API shows at least 100 commits since 2026-11-08 (page cap), at least 100 contributors (page cap), five releases between 2026-11-30 and 2026-12-07, 1,885 open issues, and 158,445 stars. [V] Inference [A]: very active and fast-moving, with frequent rule changes that also change IDs (4.3). Pre-1.0, so no API stability promise was found.

## 5. Joern's flatgraph: storage and access

### 5.1 On-disk format [V]

- Header: 16 bytes, the magic `FLT GRPH`, then a little-endian `long` holding the manifest offset (`flatgraph/core/.../storage/package.scala:8-10`, `Serialization.scala:196-203`).
- Body: one zstd-compressed block per column. Columns are: per (node kind, edge kind, direction) a delta-encoded `qty` offsets array, a `neighbors` array and an edge `property` array; per (node kind, property kind) a `qty` array and a values array (`Serialization.scala:228-282`). Primitives are stored little-endian. A node reference is an 8-byte `seq + (kind << 32)` (`Serialization.scala:105-113`). Strings go into one shared pool stored as a lengths block plus a bytes block (`Serialization.scala:150-181`).
- Trailer: a JSON manifest after 20 newlines, so `tail cpg.bin` shows it (`Serialization.scala:204-210`, `README.md`). The manifest names node, edge and property labels and points to each block. Its `version` must be `0` (`Manifest.scala:8-9`).
- The format is readable without a JVM. `allsmog/oxidized-joern` has a Rust reader for it (`cpg-rs/cpg-cli/src/flatgraph.rs`, Apache-2.0, 1 star, pinned to flatgraph 0.1.32 / Joern v4.0.555), and `SunBK201/ScubaTrace` has a Python reader (GPL-3.0). [V for their existence and header comments; their quality was not assessed]

### 5.2 Schema and memory model [V]

- flatgraph is schema-driven. Domain classes are generated from a schema (`domain-classes-generator/`, `sbt-flatgraph/`). The CPG schema is in `codepropertygraph/schema/src/main/scala/io/shiftleft/codepropertygraph/schema/*.scala`: I counted 43 `addNodeType` and 34 `addEdgeType` calls.
- Location fields in the CPG: `FILENAME` ("relative to the root path in the meta data node", mandatory, `FileSystem.scala:26-38`), `LINE_NUMBER`, `COLUMN_NUMBER`, `LINE_NUMBER_END`, `COLUMN_NUMBER_END` (all optional), `OFFSET` / `OFFSET_END` (UTF-16 offsets into `FILE.CONTENT`) (`FileSystem.scala:40-140`). Plus `FULL_NAME` ("SHOULD be human readable", language-specific) and `SIGNATURE` (`Base.scala:91-100`, `Method.scala:29`).
- The CPG schema already has annotation nodes: `TAG`, `TAG_NODE_PAIR`, `FINDING`, `KEY_VALUE_PAIR` (`Tags.scala:54-60`, `Finding.scala:36-51`), and `CONFIG_FILE` (`Configuration.scala:27`).
- Memory: the whole graph lives on the JVM heap as a few large arrays (`Graph.scala:39-51`). Loading decompresses and reads every block (`Deserialization.scala:21-130`). There is no lazy loading and no overflow to disk; both are unchecked items in the README's design list, and the 4.0 changelog says overflow was dropped as "too slow to be useful" (`joern/changelog/4.0.0-flatgraph.md`). Vendor figures for Linux 4.1: 48M nodes, 20 GB heap after import, 400 MB file. [VC]
- **Node identity:** `id() = (nodeKind << 32) | seq`, "a unique id (for this graph)" (`GNode.java:15-38`). flatgraph's own `DiffTool` warns that comparing two graphs by id is "useless" when the ids differ (`util/DiffTool.java:7-10`). Inference [A]: a rebuilt CPG, a different commit, or a schema whose kind numbering differs gives different ids for the same code. Joern ids are not usable as external keys.

### 5.3 Access from outside the JVM

| Route | Status |
|---|---|
| `joern --script x.sc` printing JSON, or `joern --server` (localhost, basic auth) | [V] flags in `console/.../BridgeBase.scala:65-81`, `165-181`. HTTP routes are documented at docs.joern.io; they come from an external library and were not re-read here (earlier research cites them) |
| Export: `joern-export` (Dot, GraphML, GraphSON, Neo4jCsv); flatgraph `formats/` also has GraphML, GraphSON and Neo4jCsv importers | [V] `flatgraph/formats/src/main/scala/flatgraph/formats/*`; earlier research for `joern-export` |
| Reading `cpg.bin` directly | [V] feasible: format in 5.1, an existing Rust reader. AppIntel would have to map labels to the CPG schema itself |
| Opening without generated classes | [V] `Deserialization.readGraph(path, None)` builds a `FreeSchema` from the manifest (`Deserialization.scala:43`, `134-160`) |

### 5.4 Keep, re-query, incremental update, overlays

- **Keep and re-query without rebuilding: yes.** `joern-parse` writes `cpg.bin` with the default overlays and the `OssDataFlow` layer already applied (`joern-cli/.../JoernParse.scala:16`, `51-58`, `91`; `DefaultOverlays.scala:18-25`). `CpgLoader.load` opens a flatgraph file directly (`codepropertygraph/.../cpgloading/CpgLoader.scala:33-45`). Each JVM start still pays the full load (5.2). A long-lived `--server` avoids paying it per query. [V for the mechanism; A for the cost trade-off]
- **Overlays.** A `LayerCreator` changes the graph in place and appends its name to `META_DATA.OVERLAYS`. It refuses to run twice and checks `dependsOn` (`semanticcpg/.../layers/LayerCreator.scala:7-36`; `MetaData.scala:27-38`). The console saves the whole graph on save or close (`Graph.scala:155-165`, `Console.scala:260`). [V]
- **Incremental update from changed source files: none found.** A grep for `incremental` in `x2cpg`, `console` and `semanticcpg` main sources finds nothing relevant. Every commit means a new `joern-parse`. [V negative, weak]
- **Format stability across versions.** Manifest version 0 throughout. The storage code changed in 2025-07 (manifest size check), 2025-10 (rename), 2026-07 (bounds checks), with no format change (GitHub API history of `core/.../storage`). [V] Loading matches node, edge and property kinds **by label name**. Labels the current schema does not know are silently skipped, and missing ones stay empty (`Deserialization.scala:44-127`). No CPG schema version is checked on load (`CpgLoader.scala:33-76`). [V] Inference [A]: an old `cpg.bin` usually opens in a newer Joern but may be silently incomplete. The safe rule is to rebuild the CPG whenever Joern is upgraded. No written compatibility promise was found. [V negative]
- flatgraph maintenance: 10 non-dependabot commits since 2026-06-08, the latest a Scala bump (2026-10-19) and Bazel support (2026-09-21). 33 stars. It has one main consumer, Joern. [V] Inference [A]: stable and low-churn, but its future is tied to Joern.

## 6. Overlap with AppIntel's planned layers

Planned layers are taken from issue #1 (intent, actors, architecture, data flows, runtime behaviour, claims with evidence and status) and from the claim model in `local-knowledge-stores-and-provenance.md` §9.

| AppIntel need | Graphify | Joern CPG | Neither |
|---|---|---|---|
| Files, symbols, imports, call graph | yes, ~40 languages, name/type-heuristic resolution, `EXTRACTED`/`INFERRED` [V] | yes, per language, with type recovery for some [V, earlier research] | |
| Dataflow / taint | no [V] | yes, on demand, k-limited [V, earlier research] | |
| SQL schema, table reads and writes | yes, from SQL files and Postgres introspection (`sql.py`, `pg_introspect.py`) [V] | no SQL frontend [V, frontend list in earlier research] | ORM models (not checked in Graphify) |
| Config (k8s, Compose, CI) | key structure only [V] | `CONFIG_FILE` nodes [V] | services and deployment topology |
| Docs, rationale, design intent | LLM-extracted, `INFERRED`, cached [V] | no | |
| Architecture grouping | Leiden communities, LLM-named, "god nodes" [V] | no | real components: service, datastore, external processor, actor |
| Cross-service / cross-language flows | file-level imports across languages; cross-repo call matching (`cross_repo_calls.py`) [V, not assessed] | one language per CPG [V] | HTTP route ↔ client and queue linking |
| Personal-data categories, GDPR concepts | no | no | yes, neither |
| Runtime observations | no | no | yes, neither |
| Claims with epistemic status, contradictions kept side by side | 3-level confidence on edges; duplicates collapsed into `also_seen` [V] | `TAG`/`FINDING` nodes, no status model [V] | the AGENTS.md classes (observed, declared, inferred, verified, contradicted, unknown) |
| Version per commit, history | one graph, `built_at_commit` [V] | one CPG per build, ids not stable [V] | validity across commits |

Inference [A]: Graphify overlaps with the *structural* part of the application-understanding layer: inventory, dependency graph, clustering, and doc-to-code links. It does not overlap with the parts that make AppIntel what it is: architecture entities with meaning, personal-data flows, evidence-backed claims and their status over time. The user's suspicion of heavy overlap holds for the structural part and not for those.

## 7. Complementarity and shared identifiers

| Key | Graphify | Joern | Usable? |
|---|---|---|---|
| File path | `source_file`, relative to the scan root when `root` is passed (`ARCHITECTURE.md:76`) [V] | `FILENAME`, relative to `META_DATA.ROOT` per the schema [V] | Yes, after normalising both to repo-relative POSIX paths. Whether every frontend follows the "relative" rule was not checked [A] |
| Line | start line only (`L42`) [V] | `LINE_NUMBER` and optional `LINE_NUMBER_END` [V] | Yes for declarations: Graphify's line should fall at or inside Joern's method span [A]. Weak for call sites: Graphify has no column, so several calls on one line are ambiguous [V for missing column] |
| Name | label such as `name()`, `.name()`; normalised id [V] | `NAME`, `FULL_NAME` (language-specific) [V] | As a cross-check on file and line, not alone |
| Node id | lossy, changes with extractor versions [V] | per-graph `(kind, seq)` [V] | No, for either |

What each would contribute [A]: Graphify supplies the cheap, broad map (inventory, SQL, config, docs, cross-language imports, communities as candidate components) and fast incremental refresh. Joern supplies the precise evidence (dataflow paths with file, line and column per step) for the source-to-sink questions the GDPR pack needs. Linking by file and line lets a Joern flow be attached to Graphify's file, function and community, and lets a Graphify `calls` edge be checked against Joern's call graph. Edge cases nobody has measured: Python decorators, overloads (Graphify moved overloaded Python functions to their implementation line in cache schema 64, `cache.py:44`), synthetic Joern methods (module-level, lambdas), and generated code. **The match rate is unmeasured.** It is the main open question for treating the two as one view.

## 8. Options and their costs

Common to every option [A]: AppIntel needs its own records for claims, evidence, runs and validity across commits (section 6, last two rows). That holds even if neither engine is ever imported. "Do we need a graph engine?" and "where do claims live?" are separate questions.

### 8.1 (a) Query on demand, store only claims and evidence

- Mechanism [P]: per analysed commit, keep `graph.json` and `cpg.bin` as cached artifacts, keyed by commit and engine version. Answer structural questions by loading `graph.json` (a serde read) and querying Joern through script or server. Store each claim's evidence as `(commit, path, line range[, column], engine, engine version, query)`, with the engine handle (Graphify id, Joern `FULL_NAME`) kept as a hint, not a key.
- Gains: no import code; engine upgrades never corrupt our store, only the cached artifacts are rebuilt; each engine stays the authority on its own facts; claims stay small.
- Costs: two runtimes beside the Rust core (Python 3.11+ and JDK 21); Joern load time per JVM start, or a resident server; cross-engine questions ("which community holds this flow's sink?") need join code in AppIntel at query time; questions across commits need both artifacts kept or rebuilt; Graphify's text-only CLI output means reading `graph.json` directly rather than using its query layer.

### 8.2 (b) Import into our own store

- Mechanism [P]: after each build, import a projection: all of Graphify's graph (small: file- and symbol-level), and from Joern only selected node kinds (FILE, METHOD, TYPE_DECL, CALL and flow results), not the full AST/CFG/PDG.
- Gains: one query surface, cross-engine joins done once at import, history across commits under our control, engine runtimes not needed at query time.
- Costs: importers to write and keep current with Graphify's fast-moving schema (4.3) and the CPG schema; a full CPG import is impractical at scale (Linux 4.1 example: 48M nodes [VC]); imported copies go stale when engine rules change, so a re-import per engine upgrade is needed; any identity we mint must come from file, line and name, since neither engine provides a stable one.

### 8.3 (c) Adopt one engine as the primary graph

- (c1) Graphify as primary: claims would be added as nodes or metadata in `graph.json`. Against it [V]: one graph, latest state only; the whole file rewritten per build; duplicates collapsed to the highest confidence; ids change across releases; no query language; Python, pre-1.0, very high churn. AppIntel would have to fork or tightly track the project.
- (c2) Joern CPG as primary: claims as `TAG`/`FINDING` nodes or a custom schema extension. Against it [V]: node ids are per graph; every commit is a full rebuild that drops anything added afterwards; extending the schema means regenerating domain classes (Scala codegen); everything lives on the JVM heap; there is no multi-version support.
- Inference [A]: (c) puts AppIntel's durable, versioned, evidence-carrying claims inside an engine whose own data is rebuilt from scratch, which is the opposite of what those claims need.

### 8.4 Summary

| | (a) on demand | (b) import projection | (c1) Graphify primary | (c2) Joern primary |
|---|---|---|---|---|
| New graph engine needed | no | no | no | no |
| Own claim store needed | yes | yes (same store) | inside graph.json | inside CPG |
| Code to write | adapters, file-and-line linker | importers + linker | schema extension, fork risk | Scala schema extension |
| Survives engine upgrades | yes (rebuild cache) | re-import needed | weak (id churn) | weak (rebuild drops claims) |
| History across commits | ours, via validity on claims | ours | none | none |
| Main risk | runtime cost of two engines at query time | import upkeep | upstream churn | per-graph ids |

## 9. Reusable parts

- Graphify CLI `extract --code-only` as a deterministic, local structural extractor, and `graph.json` as an interchange file. [P]
- Graphify's SQL extractor and Postgres introspection, for datastore facts Joern lacks. [P]
- Graphify's community detection and `graph_diff`, as candidate-component and change hints, marked as inferred. [P]
- Joern `cpg.bin` kept per commit and queried by script or server (earlier research), with dataflow as the precise evidence source. [P]
- The flatgraph format, if direct Rust reads become worth it. `oxidized-joern`'s reader shows it can be done. [P]
- Design ideas: Graphify's `EXTRACTED / INFERRED / AMBIGUOUS` labels with a numeric rubric (`docs/how-it-works.md:36-49`), and CPG `META_DATA.OVERLAYS` as a model for recording which enrichment layers were applied. [P]

## 10. License

| Component | License | Note |
|---|---|---|
| Graphify | Apache-2.0; earlier parts also MIT (`NOTICE`) | Keep both notices if redistributed [V]. Optional extras pull in other licenses (e.g. faster-whisper, yt-dlp, graspologic), not audited [A] |
| flatgraph | Apache-2.0 | [V] |
| codepropertygraph | Apache-2.0 | [V] |
| Joern | Apache-2.0 | [V]; dependency audit open (earlier research) |
| oxidized-joern | Apache-2.0 | reference only [V] |
| ScubaTrace | GPL-3.0 | do not copy code [V] |

Calling any of these as a separate process from a Rust binary raises no copyleft issue. [A, not a legal opinion]

## 11. Limits and risks

- Graphify ID churn and start-line-only locations (4.3) limit it as an evidence source to "file X, around line N". [V]
- Graphify can call cloud LLMs automatically when docs are present (4.1). Pin `--code-only` or `GRAPHIFY_BACKEND=none` until the user approves spend. [V]
- Graphify resolution is name- and type-heuristic. Many rules leave calls unresolved on ambiguity, and accuracy on our targets is unmeasured. [V for the design; A for accuracy]
- Graphify's popularity (158k stars, 1,885 open issues, created April 2026) is unusual. Its governance and bus factor were not assessed. [V for the numbers; A for the risk]
- flatgraph loads silently skip unknown labels and the CPG schema version is never checked, so a stale `cpg.bin` can be incomplete without warning. [V]
- Joern heap needs scale with the codebase, and per-repo figures are unmeasured (earlier research). [VC]
- `joern --server` runs arbitrary Scala: localhost only, never given text from the analysed repo (earlier research). Graphify's HTTP MCP server likewise binds to localhost by default. [V]
- Both engines read untrusted repositories. Graphify's code path is parsing only (the Cargo introspection reads TOML and runs nothing, `cargo_introspect.py:1-27`), but its LLM path sends doc contents to a model. [V]

## 12. Evidence links

- https://github.com/Graphify-Labs/graphify at `b2d70c5`: `ARCHITECTURE.md`, `docs/how-it-works.md`, `pyproject.toml`, `graphify/validate.py`, `ids.py`, `cache.py`, `cli.py`, `export.py`, `serve.py`, `llm.py`, `paths.py`, `extractors/engine.py`, `extractors/sql.py`, `extractors/yaml_config.py`, `scip_ingest.py`, `exporters/graphdb.py`, `callflow_html.py`, `skill.md`, `worked/mixed-corpus/graph.json`
- https://github.com/joernio/flatgraph at `79159aa`: `README.md`, `core/src/main/scala/flatgraph/storage/{package,Manifest,Serialization,Deserialization}.scala`, `Graph.scala`, `DiffGraphBuilder.scala`, `core/src/main/java/flatgraph/GNode.java`, `util/DiffTool.java`, `formats/`
- https://github.com/ShiftLeftSecurity/codepropertygraph at `7f89a05`: `schema/.../{MetaData,FileSystem,Base,Method,Tags,Finding,Configuration}.scala`, `codepropertygraph/.../cpgloading/CpgLoader.scala`
- https://github.com/joernio/joern at `02a81c2`: `changelog/4.0.0-flatgraph.md`, `console/.../BridgeBase.scala`, `console/.../Console.scala`, `console/.../workspacehandling/*`, `semanticcpg/.../layers/LayerCreator.scala`, `joern-cli/.../{JoernParse,DefaultOverlays}.scala`
- GitHub API (2026-12-08): repo metadata, releases, commit counts and contributor counts for Graphify and flatgraph; `allsmog/oxidized-joern` (`cpg-rs/cpg-cli/src/flatgraph.rs`), `SunBK201/ScubaTrace` metadata; `gh search code '"FLT GRPH"'`
- Earlier drafts: `code-property-graph-engines.md` (branch `research/code-property-graph-engines`), `local-knowledge-stores-and-provenance.md` (branch `research/local-knowledge-stores-and-provenance`)

## 13. Recommendation (for the storage decision, not the decision itself)

Proposals [P] for the user to weigh in "Storage architecture: review the findings and decide":

1. Treat "reuse an existing graph" and "own a claim store" as separate questions. The evidence supports reusing both graphs, and supports AppIntel owning claims, evidence and validity across commits in any case.
2. Rule out (c1) and (c2) unless the user values one runtime over durable claims. Both engines rebuild their graphs and neither gives stable node identity.
3. Choose between (a) and (b) after a small prototype on one or two target repositories that measures: the Graphify-to-Joern match rate on file and line; build time and size of `graph.json` and `cpg.bin`; and how often the questions the GDPR pack needs cross both engines. If cross-engine questions are frequent, (b) with a narrow projection pays off. If they are rare, (a) is cheaper.
4. In every option, key evidence on `(commit, repo-relative path, line range, column if known)` and keep engine handles only as hints.
5. If Graphify is used, run it with `--code-only` (or `GRAPHIFY_BACKEND=none`), pin its version, and rebuild on upgrade.

## 14. Where this differs from earlier research and from the ticket

- `local-knowledge-stores-and-provenance.md` §6 says Joern "recomputes the graph from source and queries it in memory; it is not a durable multi-version knowledge store". The second half holds. The first half needs a correction: a built CPG is persisted (`cpg.bin`) and can be reopened without rebuilding (5.4). What Joern lacks is incremental and multi-version updating.
- The same document recommends SQLite and "no graph database". Nothing here contradicts SQLite as the claim store. It does show that a large part of the structural graph can come from Graphify rather than being extracted by AppIntel. That earlier draft did not consider Graphify.
- `code-property-graph-engines.md` lists `joern-export` formats and server mode. Both are consistent with what I read. The server's HTTP routes were not re-verified here.
- Ticket assumptions: the Graphify URL resolves and the project is what the ticket describes [V]. The schema repository is `ShiftLeftSecurity/codepropertygraph`, not under `joernio` [V]. "Query in place without copying" works for Graphify by reading `graph.json`, and for Joern through script or server, or by reading `cpg.bin` directly. Neither offers a stable external node identity.

## 15. Remaining uncertainty

- Match rate between Graphify nodes and Joern nodes on file and line for TS, Python, Go and Java (unmeasured; needs a prototype).
- Whether every Joern frontend writes `FILENAME` relative to `ROOT`, and whether Joern assigns the same node sequence numbers when the same input is rebuilt (determinism).
- Graphify call-resolution accuracy on the chosen test applications, and its build time and `graph.json` size on mid-size repos.
- How often Graphify releases change node IDs in practice (the cache schema version is a proxy, not a count).
- Joern server HTTP routes (from an external library, not re-read) and their stability.
- Licenses of Graphify's optional extras, and Graphify's governance.
- Whether Graphify's `cross_repo_calls.py` and multi-repo `global` graph help with cross-service linking (not read in depth).
