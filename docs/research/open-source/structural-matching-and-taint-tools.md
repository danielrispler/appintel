Status: draft
Date: 2026-12-08
Ticket: https://github.com/danielrispler/appintel/issues/3

# Structural matching and taint tools: tree-sitter, ast-grep, Opengrep

Finding labels: **[V]** verified (source path or URL given), **[VC]** vendor claim, **[A]** assumption. Paths are relative to the repository named in section 3, at the commit listed there. Nothing from any examined repository was built, installed or run.

## 1. Question and short answer

Question (from the ticket): how far does a lightweight, Rust-friendly path (tree-sitter, ast-grep, Opengrep) take us in extracting routes, handlers, ORM models, outbound calls and log calls, and in tracing taint, in TypeScript/JavaScript, Python, Go, Java and Rust? Where does it stop compared with a code property graph (CPG)? What supplies cross-file symbol resolution?

Short answer:

- **Extraction** (routes, handlers, models, outbound and log calls) is well within reach. tree-sitter gives a syntax tree and a query language for all five languages. ast-grep adds a Rust library with pattern and relational rules on top of tree-sitter. Both are MIT and both are pure syntax: no name resolution, no types, no data flow. [V]
- **Taint** is covered by Opengrep, not by tree-sitter or ast-grep. Opengrep (LGPL-2.1, OCaml, separate executable) has intra-function taint, an opt-in intrafile cross-function mode, and, since v2.0.0 (2026-11-13), an opt-in cross-file ("interfile") taint mode with an in-process call graph. All five target languages have per-language interfile support entries. The interfile feature is about four weeks old at v2.1.0. [V]
- **Cross-file symbol resolution** is available from SCIP indexers (Apache-2.0 or MIT, all actively maintained) for TypeScript/JavaScript, Python, Java, Go and Rust. They are semantic indexers that need a working project environment, so they run the analysed project's toolchain. stack-graphs is archived and must not be a dependency. [V]
- **CodeQL** is unusable for us: its CLI licence bars use on non-open-source code and bars hosted-solution use. [V]
- **What this path cannot do versus a CPG**: it has no persistent, queryable graph that unifies AST, control flow, data dependence and calls. Opengrep answers per-rule source-to-sink questions and returns findings, not a graph. Section 7 lists the gaps.

## 2. Alternatives considered

| Option | Role in this ticket | Verdict |
|---|---|---|
| tree-sitter + `.scm` queries (Rust crate) | Parsing and syntactic extraction | Use as the base layer |
| ast-grep (library or CLI) | Pattern and relational matching, rewriting | Optional convenience over tree-sitter |
| Opengrep (CLI subprocess) | Taint, rule-driven matching, SARIF/JSON | Use for taint, behind an adapter |
| Semgrep CE | Upstream of Opengrep | Not examined in source here; its rules are under a restrictive licence (section 6) |
| SCIP indexers | Cross-file definitions and references | Candidate for symbol resolution; see section 4.5 |
| Language servers (tsserver, pyright, gopls, jdtls, rust-analyzer) | Same, interactive | Not examined; heavier than SCIP for batch use [A] |
| stack-graphs | Cross-file resolution from tree-sitter alone | Rejected: archived |
| CodeQL | Full semantic and taint engine | Rejected: licence |
| CPG tools (Joern and similar) | The comparison baseline | Out of scope for this ticket |

## 3. Repositories and commits examined

All shallow-cloned on 2026-12-08 into the scratchpad; read-only.

| Repository | Commit (HEAD read) | Commit date | Version / licence |
|---|---|---|---|
| tree-sitter/tree-sitter | 328fe22d576e52b9c471868a5fc077fb9ed3779f | 2026-12-07 | 0.28.0, MIT (`Cargo.toml`, `LICENSE`) |
| ast-grep/ast-grep | 9ca9126459c388d25678860a6a0af7865b1be6ce | 2026-12-08 | 0.51.3, MIT (`Cargo.toml`) |
| opengrep/opengrep | f1ed4f1c5fd1f3c1442ef28a9866b0b8d6e8e501 | 2026-12-07 | latest release v2.1.0 (2026-11-25), LGPL-2.1 (`LICENSE`, `COPYRIGHT`) |
| semgrep/semgrep-rules | 8eb1ac1eaf0926a8b0434a68552f74edcda40db4 | 2026-12-05 | Semgrep Rules License v1.0 (`LICENSE`) |
| github/stack-graphs | fcb7705d5b38ae13b3665a9b2c882e5a97243d44 | 2025-09-09 | Apache-2.0 OR MIT; archived |
| sourcegraph/scip (now scip-code/scip) | 33ef15c491cffeb774409e0fbbe78309fde5afd2 | 2026-12-06 | Apache-2.0 |
| tree-sitter/tree-sitter-typescript | 75b3874edb2dc714fb1fd77a32013d0f8699989f | 2025-01-30 | 0.23.2, MIT |
| tree-sitter/tree-sitter-javascript | 58404d8cf191d69f2674a8fd507bd5776f46cb11 | 2025-09-14 | 0.25.0, MIT |
| tree-sitter/tree-sitter-python | 26855eabccb19c6abf499fbc5b8dc7cc9ab8bc64 | 2025-09-15 | 0.25.0, MIT |
| tree-sitter/tree-sitter-go | 2346a3ab1bb3857b48b29d779a1ef9799a248cd7 | 2025-09-15 | 0.25.0, MIT |
| tree-sitter/tree-sitter-java | e10607b45ff745f5f876bfa3e94fbcc6b44bdc11 | 2025-09-14 | 0.23.5, MIT |
| tree-sitter/tree-sitter-rust | 77a3747266f4d621d0757825e6b11edcbf991ca5 | 2026-03-27 | 0.24.2, MIT |

Not cloned, read through the GitHub API (`gh api`, `gh repo view`) on 2026-12-08: github/codeql, github/codeql-cli-binaries, opengrep/opengrep-rules, sourcegraph/scip-typescript, scip-python, scip-java, scip-go, rust-lang/rust-analyzer. No commit SHAs recorded for those; licence and last-push dates only. Per-grammar licence is from the `LICENSE` file in each clone (all MIT by file presence and header only for those I opened; the others by GitHub metadata [A]).

## 4. Implementation details

### 4.1 tree-sitter

- Library: C11 runtime, incremental, error-tolerant parsing (`docs/src/index.md` in tree-sitter). Official bindings include Rust (`lib/binding_rust`). Crates in the workspace: `cli`, `config`, `generate`, `highlight`, `language`, `loader`, `tags`. [V]
- Query language: S-expression patterns with captures and predicates, documented under `docs/src/using-parsers/queries/`. [V]
- Tags: `crates/tags` implements `tags.scm` queries that yield `@definition.*` and `@reference.*` captures. Its README shows the Rust API (`TagsContext`, `TagsConfiguration`). [V]
- Grammar state for our five languages (each repo's `queries/` directory, `src/node-types.json`):

| Language | Grammar repo version | Last commit | Query files shipped | Notes |
|---|---|---|---|---|
| TypeScript (and TSX) | 0.23.2 | 2025-01-30 | highlights, locals, tags | `tags.scm` covers only TS-only constructs (interfaces, abstract classes, signatures, `new`); it does not tag ordinary function or class definitions. `decorator` node exists (17 mentions in `typescript/src/node-types.json`). |
| JavaScript | 0.25.0 | 2025-09-14 | highlights, locals, tags, injections | Needed alongside TS, since TS tags rely on it [A, not checked] |
| Python | 0.25.0 | 2025-09-15 | highlights, tags | No `locals.scm`. `tags.scm` captures definitions of classes, functions, module constants, and call references. `decorator` node exists. |
| Go | 0.25.0 | 2025-09-15 | highlights, tags | `tags.scm` captures functions, methods, types, calls, imports, package clause. |
| Java | 0.23.5 | 2025-09-14 | highlights, tags | `annotation` and `marker_annotation` nodes exist (38 mentions). Matters for Spring and JPA annotations. |
| Rust | 0.24.2 | 2026-03-27 | highlights, injections, tags | `attribute_item` node exists (13 mentions). |

- The bundled `tags.scm` files only name definitions and calls. None of them captures routes, ORM models, outbound HTTP calls or log calls: those need our own queries per framework. [V] (read all five files)
- `locals.scm` (scope and reference capture) ships only for TypeScript and JavaScript among the five. It is single-file anyway. [V]

### 4.2 ast-grep

- Workspace crates: `core`, `config`, `language`, `dynamic`, `lsp`, `outline`, `cli`, `napi`, `pyo3`, `wasm` (`crates/`). Version 0.51.3, MIT, Rust 2024 edition, `rust-version = "1.90.0"`, depends on `tree-sitter 0.27` (`Cargo.toml`). [V]
- Library use: `crates/core/src/lib.rs` documents it as "the core library", with `Pattern`, `Matcher`, `NodeMatch`, `AstGrep` and a replace API; the same file notes that "usually you will only need ast-grep CLI". The `ast-grep-config` crate exposes `RuleConfig`, `RuleCollection`, `CombinedScan` for loading and running YAML rules in-process. [V]
- Built-in parsers (feature `builtin-parser`, default on): `crates/language/Cargo.toml` lists tree-sitter grammars for Go, Java, JavaScript, Python, Rust, TypeScript and about 20 more, pinned to specific crate versions (for example `tree-sitter-typescript 0.23.2`, `tree-sitter-python 0.25.0`, `tree-sitter-rust 0.24.0`). `ast-grep-dynamic` loads further grammars at run time. [V]
- Rule format: YAML. Atomic rules (pattern, kind, regex, nth-child, range), relational rules (`inside`, `has`, `precedes`, `follows`), composite rules, `matches` references to utility rules (`crates/config/src/rule/mod.rs`, `relational_rule.rs`). Patterns use `$VAR` metavariables written in the target language's own syntax. [V]
- New `ast-grep-outline` crate: extracts items and members per file (class, method, function and so on, with per-language rule files). Its `model.rs` states that it "does not try to build a semantic graph of references, inheritance, or implemented protocols". [V]
- No taint, data-flow or cross-file facilities appear in the crates (searched README and crate list). [V by absence in the files read; no full-text audit of every crate]

### 4.3 Opengrep

- What it is: a fork of Semgrep 1.100.0 (`OPENGREP.md`), OCaml 5.3, "backed by a consortium of AppSec organisations" (README, [VC] for the backing claim). Self-contained signed binaries; Python removed in v2.0.0 (`CHANGELOG.md`). [V]
- Distribution: release v2.1.0 (2026-11-25, `gh release view`) has binaries for linux aarch64 and x86, macOS arm64 and x86, windows x86, each with `.cert` and `.sig` (Cosign). An `install.sh` script exists. No crate, no library API is offered; integration is a subprocess. [V]
- Language support: 30+ languages in README, including Go, Java, JavaScript, TypeScript, TSX, Python, Rust. Grammar sources under `languages/<lang>/` include tree-sitter and menhir parsers (for example `languages/python/{menhir,tree-sitter}`, `languages/rust/tree-sitter`). Changelog 2.0.0 and 2.1.0 mention upstreaming TypeScript and C# tree-sitter parsers and a tree-sitter-rust 0.24.2 update. [V]
- Rule format: Semgrep rule YAML. `interfaces/semgrep_interfaces/rule_schema_v1.yaml` has `mode: taint` with `pattern-sources`, `pattern-sinks`, `pattern-sanitizers`, `pattern-propagators`, and the newer `taint:` block. The README says it is "Compatible with Semgrep rules" [VC]; I did not run a compatibility test.
- Taint tiers (all [V], from `OPENGREP.md`, `docs/INTRA_FUNCTION_IMPLEMENTATION.md`, `docs/interfile/`):
  1. Per-function (default): source-to-sink within one function body.
  2. Intrafile cross-function, flag `--taint-intrafile` or rule option `taint_intrafile: true`: per-function signatures replayed at call sites in the same file, callees first via SCC order.
  3. Interfile, flag `--enable-interfile` AND rule option `options.taint_interfile: true` (the two combine by AND; `docs/interfile/05-cli-and-tools.md`). Built in v2.0.0 (changelog, PR #779). A project-wide call graph is built in process by `src/project_index/` ("projidx", no external indexer), then `src/engine/Interfile_dispatch.ml` carves a per-rule subgraph and runs a signature fixpoint. Default BFS depth is 3, settable with `--interfile-depth` (negative removes the bound).
- Interfile language handling: `docs/interfile/04-language-quirks.md` has per-language entries covering Python (`__init__.py`, re-exports, dataclasses), Go (package scope, interface dispatch by exported-ness), TypeScript/JavaScript (`tsconfig` `paths` and `exclude`, `index` files), Java/Kotlin, and Rust (`Cargo.toml` crates, `pub use`). Interface and implementation links are `Dispatch` edges. [V]
- Call graph as a product: the diagnostic tool `opengrep-interfile-graph` can dump edges as TSV (`index --dump-edges`, `edges`, `lookup`). Whether this binary is in the release assets is not verified; the asset list shows only `opengrep_*` files. [V for docs; assets unverified]
- Output: JSON and SARIF, with metavariable values and fingerprints, the enclosing function or class (`--output-enclosing-context`), and dataflow traces (changelog 2.0.0: "dataflow traces as trees"). These are what an evidence model would ingest. [V]
- The language server does not run interfile (`05-cli-and-tools.md`). [V]

### 4.4 Rule sets

- Semgrep registry rules (`semgrep/semgrep-rules`): directories per language and framework (for example `python/flask`, `python/django`, `javascript/express`, `javascript/sequelize`, `java`, `go`). They are security rules (findings), not fact extractors. Interfile taint will not run on them unchanged, because `taint_interfile: true` must be present in each rule (`05-cli-and-tools.md`). [V]
- `opengrep/opengrep-rules`: GitHub says "Fork of semgrep-rules (December 13, 2024)", archived, last push 2025-11-28; its README says the rules are "intended for research, testing & benchmarking". Its `LICENSE` is "Commons Clause License Condition v1.0" over LGPL-2.1 for "Software: semgrep-rules". [V via `gh api`]
- Where Opengrep's current rule set lives was not determined. [Unverified]

### 4.5 Cross-file resolution options

- **SCIP** (`scip-code/scip`, Apache-2.0): a protobuf index format with symbols, definitions, references and relationships. The README lists indexers: scip-java (Java, Scala, Kotlin), scip-typescript (TS, JS), rust-analyzer (Rust), scip-clang, scip-ruby, scip-python, scip-dotnet, scip-dart, scip-php. Rust bindings exist in `bindings/rust`. [V]
- Per-language indexers for our targets (licence and last push from `gh repo view`, 2026-12-08):

| Language | Indexer | Licence | Last push | Run requirement (from its README) |
|---|---|---|---|---|
| TS/JS | scip-typescript | Apache-2.0 | 2026-12-07 | Node 22 or 24; `npm install` first, `tsconfig.json` or `package.json` |
| Python | scip-python (Pyright fork) | MIT (`LICENSE.txt`, Pyright header) | 2026-12-08 | Node 16+, Python 3.10+, uses `pip` to read the environment |
| Java | scip-java | Apache-2.0 | 2026-12-08 | Gradle, Maven or Bazel build; Docker image downloads dependencies |
| Go | scip-go | Apache-2.0 | 2026-11-25 | `go.mod` project; `go install` |
| Rust | rust-analyzer `scip` subcommand | Apache-2.0 | 2026-12-08 | loads the Cargo workspace (`crates/rust-analyzer/src/cli/scip.rs`) |

- Security note: several of these run the analysed project's package manager or build (`npm install`, Gradle/Maven, `cargo` metadata, `pip`). That executes untrusted repository code, which conflicts with the standing principle that analysed repositories are data. Needs a sandbox decision. [V for the run requirements; the risk is an inference]
- **Language servers**: the same semantic engines (tsserver, pyright, gopls, jdtls, rust-analyzer) offer definitions and references over LSP. Not examined in source for this ticket. [A]
- **stack-graphs** (`github/stack-graphs`): README says "This repository is no longer supported or updated by GitHub", archived, last commit 2025-09-09. Rust, Apache-2.0 OR MIT, builds on tree-sitter 0.24. Language definitions exist only for Java, JavaScript, Python and TypeScript (`languages/`); none for Go or Rust. [V] Not recommended as a dependency.

## 5. Reusable parts

- tree-sitter Rust crate plus the five grammar crates, and the `tags` crate for definitions and calls. Direct Rust dependencies, MIT. [V]
- ast-grep `ast-grep-core`, `ast-grep-config` as library crates, if pattern and relational rule matching is wanted without writing raw queries. Same tree-sitter underneath; version skew (ast-grep on tree-sitter 0.27, repo at 0.28) means one dependency tree should be chosen. [V]
- Opengrep as an external tool: rule YAML in, JSON or SARIF out. The Semgrep rule schema is a reusable, documented rule format.
- SCIP protobuf schema and Rust bindings as the interchange format for symbol data.
- Opengrep's per-language call-graph rules (`src/project_index/Index_lang_rules.ml`) are reusable as reference reading, not as code, since the code is OCaml.

## 6. Licences and what they mean

| Component | Licence | Consequence for AppIntel |
|---|---|---|
| tree-sitter, grammars | MIT | Free to embed |
| ast-grep | MIT | Free to embed |
| Opengrep | LGPL-2.1 (`LICENSE`, `COPYRIGHT`) | Calling the released binary as a separate process creates no linking. Redistributing the binary needs the licence text and source offer; modifying Opengrep means publishing those modifications. Legal reading is an assumption [A]; get counsel before shipping a bundled binary |
| SCIP, scip-typescript, scip-java, scip-go, rust-analyzer | Apache-2.0 | Free to use and redistribute with notices |
| scip-python | MIT (Pyright) | Free |
| stack-graphs | Apache-2.0 OR MIT | Free, but unmaintained |
| semgrep-rules (registry) | Semgrep Rules License v1.0 | `LICENSE` file is a one-line pointer. The page https://semgrep.dev/legal/rules-license (fetched 2026-12-08, summarised by the fetch tool, not read in full) grants use "only for your own internal business purposes", and says it "does not allow you to distribute the rules, or to make them available to others as a service". We cannot bundle or serve these rules in a product. [V, page read via summarising tool] |
| opengrep-rules | Commons Clause over LGPL-2.1 (snapshot of the older semgrep-rules licence), archived | The Commons Clause forbids "Sell" of a product whose value derives substantially from the software, which would plausibly cover a paid product built on the rules. Treat as unusable for bundling [A on the legal reading; V on the text] |
| CodeQL CLI | GitHub CodeQL Terms and Conditions (`github/codeql-cli-binaries` `LICENSE.md`) | Permits analysing open-source code, academic research and demonstration. Forbids use on non-open-source code (example given: private repo) and on automated analysis or CI outside open source, except under a paid GitHub Advanced Security licence. Forbids offering it "as a hosted solution". The `github/codeql` query repo is MIT, but the engine is not. The `github/codeql` README says closed-source use needs a separate commercial licence. [V] Not usable for AppIntel without a commercial deal. |

Practical consequence: write our own rules (Opengrep taint rules and tree-sitter or ast-grep queries). Do not ship Semgrep-registry rules. Reading them for ideas is a separate question for counsel.

## 7. Limits and risks, and what this path cannot do that a CPG can

Limits of the structural layer (tree-sitter, ast-grep):

- Syntax only. No types, no resolved names, no call targets. `app.get("/x", handler)` is matched by shape; whether `app` is an Express app, and what `handler` refers to in another file, is not known. [V by design: `ast-grep-outline` states it; tree-sitter is a parser]
- Framework knowledge is ours to write per framework (decorators, routers, ORM declarations). Bundled `tags.scm` files do not cover them. [V]
- Dynamic features (reflection, decorators that register at run time, metaprogramming, string-built routes) are invisible. [A, general property]

Limits of Opengrep taint:

- Per-rule source-to-sink answers, returned as findings. There is no queryable whole-program graph. The call graph is internal; the dump tool is diagnostic. [V]
- Interfile is opt-in twice (flag and rule option) and recent (v2.0.0, 2026-11-13). It bounds call depth by default at 3. It does not run in the language server. [V] Recall depends on projidx's per-language resolution rules. Opengrep's own docs say that "when recall is missing for a language, the fix is a few lines in this repo" (`docs/interfile/README.md`), which is a vendor-side admission that gaps exist. [V text; gap size unmeasured]
- Rules must say what is a source and a sink. It finds flows we describe; it does not discover data stores or recipients by itself. [A]
- Type-awareness: README claims "semantic and type-aware matching" [VC]. Depth per language not measured.
- Compatibility with Semgrep rules is a README claim [VC]. A fork from 1.100.0 may diverge from newer Semgrep rule features. [A]

What a CPG gives and this path does not:

1. One persistent graph holding AST, control flow, data dependence and call edges, queryable with arbitrary traversals and reusable across questions. Here each question is a separate rule run.
2. Flow queries with user-chosen endpoints (any node to any node, "what reaches this log call from any personal-data field") without writing a source and sink spec per question. Opengrep needs the spec up front.
3. Path enumeration and a single trace format across languages for evidence. Opengrep gives per-finding traces in its own JSON.
4. Cross-language flows (frontend to backend to database). Opengrep interfile builds one graph per `(language, project_root)` (`Interfile_dispatch`), so flows crossing languages are not followed. [V]
5. Incremental updates against a stored graph. Opengrep interfile rebuilds the graph each scan ("no long-lived caches", `docs/interfile/README.md`). [V]

I did not examine Joern or any CPG tool in this ticket, so statements about what a CPG provides are the general definition, not measured here. [A]

## 8. Evidence links

- tree-sitter docs: https://github.com/tree-sitter/tree-sitter/tree/328fe22d576e52b9c471868a5fc077fb9ed3779f/docs/src ; tags crate: `crates/tags/README.md`
- Grammar queries: `queries/tags.scm` in each grammar repo at the commits in section 3
- ast-grep: `Cargo.toml`, `crates/core/src/lib.rs`, `crates/language/Cargo.toml`, `crates/config/src/rule/mod.rs`, `crates/outline/src/model.rs` at 9ca9126
- Opengrep: `README.md`, `OPENGREP.md`, `CHANGELOG.md`, `COPYRIGHT`, `LICENSE`, `docs/INTRA_FUNCTION_IMPLEMENTATION.md`, `docs/interfile/*.md`, `interfaces/semgrep_interfaces/rule_schema_v1.yaml`, `src/project_index/`, `src/engine/Interfile_dispatch.ml` at f1ed4f1; release assets via `gh release view v2.1.0 -R opengrep/opengrep`
- Semgrep Rules License: https://semgrep.dev/legal/rules-license
- opengrep-rules `LICENSE`: `gh api repos/opengrep/opengrep-rules/contents/LICENSE`
- CodeQL CLI terms: https://raw.githubusercontent.com/github/codeql-cli-binaries/main/LICENSE.md ; `github/codeql` README licence section
- SCIP: `README.md` in scip-code/scip at 33ef15c; indexer READMEs via `gh api repos/sourcegraph/<name>/readme`; `crates/rust-analyzer/src/cli/scip.rs` in rust-lang/rust-analyzer
- stack-graphs `README.md` archive notice at fcb7705

## 9. Recommendation

Proposal (not a decision):

1. Use tree-sitter (Rust crate, five grammars) as the parsing layer, and write framework-specific extraction queries ourselves for routes, handlers, models, outbound calls and log calls. Consider ast-grep as the pattern layer on top if its relational rules save query work; the two are the same grammars, so this is a convenience choice, not an architecture choice.
2. Use Opengrep as a subprocess adapter for taint, with our own rules marked `taint_interfile: true` where needed, JSON output ingested as evidence. Start with intrafile and per-function modes and treat interfile as experimental until measured on a sample repo for each language.
3. For cross-file resolution, evaluate SCIP indexers on a small repo per language, starting with Go, Rust and TypeScript. Decide the sandbox policy for indexers that run package managers before using them on untrusted code.
4. Do not depend on stack-graphs or CodeQL. Do not bundle Semgrep registry rules or the opengrep-rules snapshot.
5. Treat the CPG gap as real: if the product needs flow queries with free endpoints or cross-language flows, this path is a first stage, not the end state. That decision belongs to a later ticket after a prototype measures recall.

## 10. Remaining uncertainty

- Recall and precision of Opengrep interfile taint on real TS, Python, Go, Java and Rust web apps: not measured. The feature is under a month old.
- Whether `opengrep-interfile-graph` ships in release binaries, and whether Opengrep exposes its call graph in a stable format. Unverified.
- Which maintained rule sets Opengrep recommends now that `opengrep-rules` is archived. Unverified.
- Exact Semgrep Rules License text: read through a summarising fetch, not the full page.
- Legal reading of LGPL-2.1 for a bundled Opengrep binary and of the Commons Clause: assumptions, not legal advice.
- Per-grammar licence for each grammar beyond the `LICENSE` file headers I opened. All five carry a `LICENSE` file; I treated them as MIT.
- Language servers as a SCIP alternative: not examined.
- How well tree-sitter grammars handle current language syntax (the TypeScript grammar's last commit is 2025-01-30). Not tested.
- Whether SCIP indexers work without building or installing the target project's dependencies, and with what loss of resolution. Not tested.
