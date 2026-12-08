Status: draft
Date: 2026-12-08
Ticket: [#10 Local stores and provenance standards for the knowledge model](https://github.com/danielrispler/appintel/issues/10)

# Local knowledge stores and provenance standards

Evidence labels: **[V]** verified in a primary source (path or URL given), **[VC]** vendor claim (project's own description, not tested), **[A]** assumption or proposal of this document. Nothing from any cloned repository was built or run; all clones are shallow and were only read.

## Short answer

Use **SQLite** (Rust crate `rusqlite` with the `bundled` feature) as the single local store for the Application Knowledge Model. Model entities, relations, claims and evidence as ordinary tables, run graph traversals with recursive CTEs, and keep one snapshot or validity range per commit. It is the only candidate that is simultaneously mature, public domain, Rust-bound, and promised file-format stable (to 2050). No candidate graph engine beats it on the facts checked here:

- **Kuzu** is archived (its repo says so).
- **CozoDB** has had no release since 2023-12-11 and no commit since 2024-12-04, and promises no storage compatibility before 1.0.
- **SurrealDB** core is BSL 1.1, not open source.
- **DuckDB** and its graph extension are healthy and MIT, but DuckDB is an analytics engine; the graph extension is explicitly a research project.
- **Oxigraph** is healthy (Apache-2.0 / MIT) and is the only store with native RDF named graphs and triple terms, but it is RocksDB-based, RDF 1.2 support is behind a feature flag, and the RDF 1.2 spec is not yet a Recommendation.

For provenance, borrow shapes rather than adopt a whole standard as the store schema: Wikidata's statement / reference / rank model for conflicting claims, W3C PROV (Entity, Activity, derivation) for lineage, CycloneDX `evidence.identity` (field, confidence, methods, tools) and SARIF `baselineState` / `partialFingerprints` for per-result evidence and cross-run tracking. Offer PROV-O or SARIF/CycloneDX as export profiles later. Identity: a SCIP-like or Kythe-VName-like structured symbol string plus purl for packages, and a Backstage-style `kind:namespace/name` reference for architecture-level entities.

## 1. Question

Which embedded stores and provenance standards could hold the Application Knowledge Model in a local CLI (entities, relations, claims with status and confidence, links to evidence, a version per commit, incremental updates), and what does each cost in maturity, license and Rust integration? (Ticket body.)

## 2. Alternatives considered

Stores (section 3), provenance and claim models (section 4), identity precedents (section 5), code-graph persistence (section 6), versioning patterns (section 7).

## 3. Stores: repositories, versions, details

Commits read (shallow clones, date is the commit date of the clone head, read 2026-12-08):

| Repo | Commit read | Commit date |
|---|---|---|
| kuzudb/kuzu | 89f0263cc7a1fd9c396d2c4953747a013556a7f9 | 2025-10-10 |
| cozodb/cozo | 481af058abac9444ea8c9c52c78f096ed4b5bfc4 | 2024-12-04 |
| oxigraph/oxigraph | a53feb47dc7cbbcbbbaa17e08b2f87fce1e563de | 2026-12-08 |
| surrealdb/surrealdb | 1b73f91bc12f462ba6eb9cd792d3e8f3336fb619 | 2026-11-17 |
| duckdb/duckdb | ccdebb5094fe80f58214002475125366c79acc73 | 2026-12-08 |
| cwida/duckpgq-extension | bc47c76d12305d50106aa94d37e1469470e70408 | 2026-12-08 |
| rusqlite/rusqlite | 993353cfcff294c36d7109e6c691becac8777d1b | 2026-12-08 |
| duckdb/duckdb-rs | aede0072d9a4333631e89bf3ba3a864af4b5633d | 2026-12-04 |

### 3.1 SQLite (via rusqlite)

- Rust: `rusqlite` 0.43.0, MIT, `bundled` feature compiles SQLite from source; the bundled header is SQLite 3.55.0. [V] `rusqlite/Cargo.toml` (lines `version`, `license`, `bundled`), `rusqlite/libsqlite3-sys/sqlite3/sqlite3.h:149`.
- License: public domain. [V] https://www.sqlite.org/copyright.html
- File format: "stable", backward compatible to 2004, with a stated commitment to support to 2050. [V] https://www.sqlite.org/onefile.html and https://www.sqlite.org/lts.html
- Graph ability: no graph query language. Recursive common table expressions give transitive closure and path queries. [V] https://www.sqlite.org/lang_with.html (section "Recursive Common Table Expressions"). Native JSONB storage exists for semi-structured payloads. [V] https://www.sqlite.org/json1.html
- Cost: multi-hop queries over large graphs will be slower than a native graph engine. Whether that matters at proof-of-concept scale is not measured here. [A]
- Single-writer; fine for a local CLI. [A] (standard SQLite behaviour; not re-checked in this run)

### 3.2 DuckDB and DuckPGQ

- DuckDB: MIT, Stichting DuckDB Foundation, latest release v2.0.1 (2026-11-20). [V] `duckdb/LICENSE`, `gh api repos/duckdb/duckdb/releases/latest`.
- Rust: `duckdb` crate (duckdb-rs, MIT) version 1.20001.0, `bundled` feature available. [V] `duckdb-rs/Cargo.toml`, `crates/duckdb/Cargo.toml`.
- Storage format: versioned. `src/storage/storage_info.cpp` lists storage versions v0.10.0 to v2.1.0 and defines a default storage version, so files are versioned but the format has changed across releases, and the `latest` alias exists. [V] `duckdb/src/storage/storage_info.cpp`. I did not verify the stated forward/backward compatibility policy on duckdb.org (the page fetched but no matching text was extracted). [unverified]
- Graph: DuckPGQ community extension implements SQL/PGQ (`CREATE PROPERTY GRAPH`, `GRAPH_TABLE ... MATCH`). MIT. README calls it "a research project and a work in progress"; from DuckDB v2.0 users must opt in with `SET active_grammar_extensions = ['duckpgq']`. [V] `duckpgq-extension/README.md`, community-extensions `extensions/duckpgq/description.yml`.
- Fit: columnar OLAP engine; good for analytics over many facts (counts, joins), weaker as a transactional store with many small incremental writes. [A]

### 3.3 Kuzu

- Repo `kuzudb/kuzu` is archived (GitHub `archived: true`); README: "We are archiving the KuzuDB project"; prior releases remain usable. Last release v0.11.3, 2025-10-10. MIT. [V] `kuzu/README.md`, `gh api repos/kuzudb/kuzu`.
- Rust binding: `tools/rust_api/Cargo.toml` is crate `kuzu` version 0.11.1 (lags v0.11.3), builds C++ via `cmake` and `cxx` (pinned `=1.0.138`). [V]
- Capabilities: property graph, Cypher, columnar storage, full-text and vector indexes. [V] README.
- Forks exist (e.g. Kineviz/bighorn, pushed 2026-08-10, 136 stars); I did not read them or assess their governance. [V] for existence via `gh api .../forks`; maintenance quality unverified.
- Verdict: do not build on it. The file format is frozen at an unmaintained version and extension distribution now needs self-hosting (README).

### 3.4 CozoDB

- v0.7.6, MPL-2.0, latest release 2023-12-11, last commit in the clone 2024-12-04, repo not archived. [V] `cozo/cozo-core/Cargo.toml`, `gh api repos/cozodb/cozo/releases/latest`.
- Datalog queries with recursion, HNSW vector search, full-text search; storage backends include in-memory, SQLite, RocksDB, TiKV. "Time travel" via a `Validity` type is built in (`cozo-core/src/data/value.rs:112`). [V] `README.md`, `cozo-core/src/storage/`.
- Stated status: "Versions before 1.0 do not promise syntax/API stability or storage compatibility." [V] `cozo/README.md` line 392.
- Verdict: Datalog plus validity is the closest conceptual match to claims-over-time, but maintenance has stalled and format compatibility is unpromised. Useful as a design reference, not a dependency. [A]

### 3.5 Oxigraph

- Oxigraph: Apache-2.0 or MIT dual licence files; latest release v0.5.13 (2026-10-22); main branch is 0.6.0-dev, Rust 1.87; active (commit date 2026-12-08). [V] `LICENSE-APACHE`, `LICENSE-MIT`, `Cargo.toml`, `gh api`.
- RocksDB-backed store by default (`rocksdb` default feature) plus an in-memory store; also a standalone `spareval` SPARQL evaluator and `oxrdf`, `oxttl`, `oxjsonld`, `oxrdfcanon` crates usable without the database. [V] `lib/oxigraph/Cargo.toml`, `README.md`.
- RDF-star support was removed in favour of RDF 1.2 triple terms behind the `rdf-12` cargo feature; existing databases were migrated on first open of 0.5; serialisations changed. [V] `CHANGELOG.md` lines 185-197, `lib/oxigraph/Cargo.toml:26`. README: "preliminary support for 1.2 RDF and SPARQL drafts" [V].
- Named graphs: RDF datasets are supported (TriG, N-Quads, SPARQL Update). [V] README spec list.
- Verdict: the right choice if we commit to RDF/SPARQL as the model; an export/interchange target otherwise. The RocksDB native build is a heavier dependency than SQLite. [A]

### 3.6 SurrealDB embedded

- Core repo licence is Business Source License 1.1 with an additional-use grant forbidding use as a "Database Service", Change Date 2030-01-01, Change License Apache-2.0. README: SDKs are Apache/MIT; core database code is BSL. [V] `surrealdb/LICENSE`, `README.md` lines 460-462. `Cargo.toml` uses `license-file`. [V]
- Embedded engines `kv-mem`, `kv-surrealkv` exist in `surrealdb/Cargo.toml`; workspace version 4.1.0-nightly, latest release v4.0.2 (2026-12-04). [V]
- Note: the LICENSE file header names "SurrealDB 3.0" as Licensed Work while the workspace is 4.x; I did not resolve whether the grant applies unchanged. [unverified]
- Verdict: not open source in the OSI sense, conflicts with the open-source-first principle in `AGENTS.md`. Exclude.

### 3.7 In-memory graph with files in Git

- Not a repository to examine. Pros: diffable, trivially versioned per commit. Cons: no query engine, no incremental indexes, merge conflicts on generated files; large models bloat Git. [A]
- Useful as an **export** (canonical, sorted JSON or N-Quads of one snapshot) rather than the working store. [A]

### 3.8 Comparison

| Store | Licence | Maintained (2026-12-08) | Rust | Graph queries | Format stability |
|---|---|---|---|---|---|
| SQLite | public domain | yes (3.55.0 bundled) | rusqlite, bundled | recursive CTE | promised to 2050 [V] |
| DuckDB | MIT | yes (v2.0.1) | duckdb-rs, bundled | SQL/PGQ via research extension | versioned, evolving |
| Kuzu | MIT | archived | `kuzu` crate (C++ via cxx) | Cypher | frozen, unmaintained |
| CozoDB | MPL-2.0 | stalled (2023-12 release) | native Rust | Datalog | none before 1.0 [V] |
| Oxigraph | Apache-2.0 / MIT | yes | native Rust + RocksDB | SPARQL | auto-migrated across 0.5 [V] |
| SurrealDB | BSL 1.1 | yes | native Rust | SurrealQL | not checked |

## 4. Provenance and claim models

- **W3C PROV-O**: W3C Recommendation 30 April 2013; ontology with `prov:Entity`, `prov:Activity`, `prov:wasDerivedFrom` among others. [V] https://www.w3.org/TR/prov-o/. Fit: lineage ("claim X was derived from artifact Y by tool run Z"). Heavy as a storage schema; light as an export vocabulary. [A]
- **RDF 1.2 triple terms / reifiers / datasets**: RDF 1.2 Concepts is a W3C Candidate Recommendation Draft (16 November 2026), not yet a Recommendation; it defines reifying triples (`rdf:reifies`) whose subject is a reifier. Datasets reference RDF 1.1 Datasets. [V] https://www.w3.org/TR/rdf12-concepts/. RDF-star (the earlier community draft) is what Oxigraph dropped. Cost: statements about statements need either reifiers or named graphs; querying needs SPARQL.
- **Wikidata / Wikibase statement model**: a Statement is `Statement(Entity Snak {PropertySnak} {ReferenceRecord} Rank)`; ranks are Preferred, Normal (default), Deprecated; more than one statement per property may coexist and any number may share a rank. [V] https://www.mediawiki.org/wiki/Wikibase/DataModel, https://www.wikidata.org/wiki/Help:Ranking. This is the best precedent for **contradictory claims kept side by side** with references, which matches the AGENTS.md epistemic rules. Map: `rank` becomes our status/selection, references become evidence links. [A]
- **SARIF** (schema in `sarif-2.2/schema/sarif.json`; 2.2 is the OASIS repo's working version, the published standard is 2.1.0 [unverified date]): result fields include `baselineState` (new, unchanged, updated, absent), `rank` (0 to 100), `precision` (0 to 100 confidence), `suppressions`, `fingerprints`, `partialFingerprints`, `codeFlows`, `provenance`. [V] `sarif.json` lines 1957-2090. Useful for the **findings** output of compliance evaluation, and for tracking a result across commits via fingerprints. Not a knowledge-model schema.
- **CycloneDX 1.7**: `component.evidence.identity` has `field`, `confidence` (0 to 1), `concludedValue`, `methods` (each with `technique` and `confidence`), `tools`; `evidence` also has `occurrences`, `callstack`, `licenses`, `copyright`. [V] `CycloneDX/specification/schema/bom-1.7.schema.json` (definitions `componentEvidence`, `componentIdentityEvidence`). Good template for "a concluded value, with the methods that support it and a numeric confidence"; Apache-2.0 repo. Component-centric though.
- **in-toto Statement v1**: `_type`, `subject` (array of ResourceDescriptor, matched by digest), `predicateType`, `predicate`. [V] `in-toto/attestation/spec/v1/statement.md` lines 11-65. Fit: tamper-evident, signed packaging of an evaluation result about an artifact digest, a later concern. Overkill for local storage. [A] Apache-2.0 [V].

## 5. Identity precedents

- **Backstage entity reference**: `[<kind>:][<namespace>/]<name>`; defaults apply only in input YAML, and "in protocols, storage..." full references are used. Location provenance via `backstage.io/managed-by-location`. [V] `backstage/docs/features/software-catalog/references.md` lines 28-84, `well-known-annotations.md`. Good for architecture-level entities (service, datastore, actor). Apache-2.0 [V].
- **Package URL (purl)**: standard ECMA-427, `pkg:` scheme, spec in `purl-spec/docs/specification/standard`. [V] `purl-spec/docs/specification/README.md`. Use for third-party dependencies and processors. MIT [V].
- **SCIP symbols**: `<scheme> ' ' <package> ' ' (<descriptor>)+` with package = manager, name, version; descriptors suffix-typed (`/` namespace, `#` type, `.` term, `(...)` method). `local <id>` for document-local symbols. [V] `scip/scip.proto` lines 150-190. Apache-2.0 [V]. Best precedent for code-level symbol identity.
- **Kythe VName**: five fields (signature, corpus, root, path, language) as the unit of storage. [V] `kythe/kythe/proto/storage.proto:38-91`. Apache-2.0 [V].
- **OpenTelemetry resource identity**: resource attributes such as `service.name` and `telemetry.sdk.*` identify the producer; `service.name` is an SDK-required default. [V] https://opentelemetry.io/docs/specs/semconv/resource/ (I read only the general section; `service.instance.id` rules were not confirmed). Use `service.name` and `service.version` to join runtime evidence to model entities. [A]

## 6. How code-graph systems persist and query

- **Joern**: graph held in memory with flatgraph (columnar arrays), replacing overflowdb in 4.0; changelog gives Linux kernel numbers (48M nodes, 20 GB heap, 400 MB on disk vs 2600 MB) and says the old overflow-to-disk feature "was too slow to be useful" so it was not reimplemented. [V] `joern/changelog/4.0.0-flatgraph.md`. Release v4.0.705 (2026-12-08), Apache-2.0 [V]. Lesson: Joern recomputes the graph from source and queries it in memory; it is not a durable multi-version knowledge store.
- **Kythe**: stores a stream of `Entry` (source VName, edge kind, target, fact name, fact value) as the primary unit; serving tables are built from this. [V] `storage.proto:101-110`, https://kythe.io/docs/schema/. Latest release v0.0.76 (2026-07-16) [V].
- **Glean** (Meta): facts in an immutable, deduplicated store on RocksDB (or LMDB), with **stacked databases** (a layer on a base DB, iterated base first) and **incrementality by ownership**: facts have owners ("units", e.g. files); an ownership set is a unit or a boolean combination of units; a fact that already exists still records its additional owner. [V] `Glean/glean/website/docs/implementation/db.md` (lines 9-18, 145-153), `incrementality.md`. BSD licence [V: header "BSD License"; exact clause count not read]. Lesson: **dedupe facts and track which source unit produced each fact**, so a commit change replaces only the affected units' facts.
- Decision implication: keep durable, evidence-backed claims in our store; for structural questions ("who calls X") ask a code engine (Joern, SCIP indexers, Kythe-like) on demand and store only the derived claims plus a pointer to the producing run. [A]

## 7. Versioning patterns for a model that changes per commit

- **Full snapshot per commit**: simple, wasteful; fine if dedupe by content hash (Git does this). [A]
- **Delta / ownership per unit (Glean-style)**: each fact has an owner (file or analysis unit); on a new commit, re-run affected units and swap their facts. [V for Glean's mechanism; A for adopting it]
- **Validity ranges** on each claim: `valid_from_commit`, `valid_to_commit` (nullable). Cozo has a native `Validity` type for this (section 3.4) [V]; in SQLite it is two columns. [A]
- **Bitemporal**: separate "when true in the code (commit)" from "when we learned it (analysis run)". SQLite and DuckDB core do not provide SQL:2011 system-time tables; I did not find `FOR SYSTEM_TIME` in DuckDB's parser directory (grep, negative) [V negative, weak]. Implement with explicit columns. DuckLake / Iceberg time travel exists in the DuckDB ecosystem (README) but is a heavier dependency than we need. [V] `duckdb/README.md`
- **SARIF baselineState** is a ready precedent for new / unchanged / updated / absent between two runs. [V]

## 8. Reusable parts

- Schema shapes: Wikibase statement / reference / rank; CycloneDX evidence identity (confidence, methods, tools); SARIF baselineState and fingerprints; SCIP symbol grammar; purl.
- Libraries: `rusqlite` (bundled), optionally `oxrdf` / `oxttl` / `oxjsonld` for RDF export without the database. [A]

## 9. Sketch of a minimal model (proposal)

Proposal only, not a design decision:

- `entity(id, kind, key, ...)` where `key` is a SCIP-like or purl or Backstage-style reference.
- `claim(id, subject, predicate, object_or_value, status, confidence, valid_from, valid_to, run_id)` with `status` in {observed, declared, inferred, verified, contradicted, unknown} (the epistemic classes in `AGENTS.md`).
- `evidence(id, claim_id, kind, locator, digest, method, tool, run_id)` (locator = file, line range, commit).
- `run(id, tool, version, commit, started_at)` for PROV-style activity lineage.
- Contradictions are separate claims, never overwritten; "selected" claim is a derived view (Wikidata rank idea).

## 10. Limits, risks, licence summary

- Licences found: SQLite public domain; DuckDB, DuckPGQ, Kuzu, rusqlite, duckdb-rs MIT; Oxigraph Apache-2.0/MIT; CozoDB MPL-2.0; SurrealDB core BSL 1.1; Joern, Kythe, SCIP, Backstage, CycloneDX, in-toto Apache-2.0; Glean BSD; purl MIT [V: licence files or manifests as cited].
- SQLite risks: weak graph queries and no built-in time travel; mitigated by proof-of-concept scale and explicit validity columns. Not benchmarked here. [A]
- RDF path risk: RDF 1.2 is still a Candidate Recommendation Draft (16 Nov 2026) and Oxigraph's 0.5 changed triple-term handling and serialisation, so tracking RDF 1.2 means ongoing migration cost. [V]
- DuckPGQ is research-grade by its own README. [V]
- Kuzu fork landscape unassessed.

## 11. Evidence links

All URLs and paths are cited inline. Clones were kept outside the repo in the session scratchpad; commit SHAs are in section 3. Web pages read 2026-12-08: PROV-O, RDF 1.2 Concepts, Wikibase DataModel, Wikidata Help:Ranking, OpenTelemetry resource semconv, Kythe schema, SQLite pages (onefile, lts, copyright, json1, lang_with). Glean and Joern were read from their cloned docs.

## 12. Recommendation

1. Store: SQLite via `rusqlite` (bundled) as the one durable store; no graph database in the proof of concept.
2. Model: claims table with explicit status, confidence and validity-by-commit; evidence rows with locator and digest; runs as PROV-style activities; contradictions as separate rows (Wikidata rank idea).
3. Versioning: Glean-style ownership by file or analysis unit plus validity ranges; SARIF-style baselineState when comparing two commits.
4. Identity: SCIP-like symbols for code, purl for packages, `kind:namespace/name` for architecture entities, plus a stable run and commit id.
5. Interchange later, not now: PROV-O / RDF export (Oxigraph crates), SARIF for findings, CycloneDX or in-toto only if signed or BOM-style output is required.
6. Revisit if: recursive-CTE queries are measurably too slow on a real target repo (then try DuckDB as an analytics sidecar, or Oxigraph if RDF is chosen).

## 13. Remaining uncertainty

- No benchmark of recursive CTE graph queries at realistic model sizes. [A]
- DuckDB's stated storage compatibility policy not read (docs page fetched without matching text).
- SARIF 2.1.0 publication date and OTel `service.instance.id` rules not confirmed.
- SurrealDB LICENSE header names "SurrealDB 3.0"; applicability to 4.x not resolved.
- Kuzu forks' maintenance and format compatibility not assessed.
- Glean's exact BSD clause variant, and Joern, Kythe and Glean query performance, not measured.
