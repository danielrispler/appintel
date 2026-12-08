Status: draft
Date: 2026-12-08
Ticket: https://github.com/danielrispler/appintel/issues/2

# Code property graph engines: Joern and privado-core

Marks used below: **[V]** verified in source or at a URL, **[VC]** vendor claim, **[A]** assumption.

## Short answer

**Joern: yes, as an on-demand dataflow engine, with conditions. privado-core: no, not as a dependency.**

- Joern (Apache-2.0, very active) has source frontends for JS/TS, Python, Go, Java and Rust, plus a dataflow engine, a scriptable CLI and an HTTP server mode. It runs as a separate JVM 21 process. [V]
- Maturity is uneven. Java, JS/TS, Python and Go have dataflow tests. The Rust frontend exists but has no dataflow test at the commit read, so treat Rust dataflow as unproven. [V]
- The engine's call-depth limit is 4 by default. Cross-service and cross-language flows are not modelled. Joern sees one codebase per CPG. [V]
- privado-core is LGPL-3.0 and has had no commit on `main` since 2024-08-29 (last on `dev`: 2024-11-21). It is in-process Scala glued to a Privado-maintained Joern fork, with pre-2025 Joern internals. Its useful part is the personal-data rule set, and that has a Commons Clause restriction. [V]
- Recommendation: use upstream Joern for dataflow, behind a Rust adapter that drives it as an external process. Study privado-core's rules and output shape, but do not build on it. Check the rules license with counsel before reusing any of the rules. Re-derive the GDPR source/sink rules for our own pack.

## 1. Question

Can Joern, alone or through privado-core, serve as AppIntel's on-demand dataflow engine, for TS/JS, Python, Go, Java and Rust, driven from another process, under what license, and with what cross-file, cross-service and cross-language limits? (Ticket #2.)

## 2. Alternatives considered

| Option | Verdict |
|---|---|
| Upstream Joern as external process | Recommended |
| privado-core as a library or CLI | Rejected (stale, LGPL, forked Joern, Docker-based CLI) |
| privado rules only, run on our own engine | Possible later; license check needed first |
| Other engines (CodeQL, Semgrep, etc.) | Out of scope for this ticket |

## 3. Repositories and versions read

All shallow clones, read only, nothing built or run. Scratch dir: `/private/tmp/claude-501/-Users-danielrispler-work-appintel/49a4c2c5-24ed-4093-85d5-4f44dd4cf0f8/scratchpad/research/code-property-graph-engines/`.

| Repo | Commit read | Commit date | License (GitHub API / file) |
|---|---|---|---|
| joernio/joern | `02a81c27cff9c655998d3dccb520dc500f38c4e2` | 2026-12-08 | Apache-2.0 (`LICENSE`; `build.sbt` `licenses`) [V] |
| Privado-Inc/privado-core | `8f6de3b9965ffb0929afe97b288105e9b37a5ab2` (`main`) | 2024-08-29 | LGPL-3.0 (`COPYING`, `COPYING.LESSER`) [V] |
| Privado-Inc/privado | `2de3b2f5ccf2a0d512e72f852e1256bdb032aa55` | 2026-10-14 | LGPL-3.0 for code; `rules/LICENSE` adds Commons Clause [V] |

Also checked through the GitHub API only (not cloned): `Privado-Inc/privado-cli` (last push 2024-03-19, LGPL-3.0) and `Privado-Inc/joern` (a fork, Apache-2.0, last commit 2025-05-22).

Joern latest release at read time: `v4.0.705`, published 2026-12-08 (`gh api repos/joernio/joern/releases/latest`). [V]

## 4. What each project implements

### Joern frontends [V: `joern-cli/frontends/*`, `build.sbt`]

Frontends present: c2cpg, csharpsrc2cpg, ghidra2cpg, gosrc2cpg, javasrc2cpg, jimple2cpg, jssrc2cpg, kotlin2cpg, php2cpg, pysrc2cpg, rubysrc2cpg, swiftsrc2cpg, abap2cpg, rust2cpg.

The public docs list 12 frontends and omit Rust (https://docs.joern.io/frontends/). The repo has `rust2cpg`, so the docs lag the code. [V]

| Target language | Frontend | Main-source lines | Test files | Dataflow tests | Last commit touching it | Commits touching it since 2026-09-08 |
|---|---|---|---|---|---|---|
| TS/JS | jssrc2cpg (Babel-based astgen binary) | ~8.9k | 48 | yes (`.../jssrc2cpg/dataflow/DataflowTests.scala`) | 2026-12-03 | 25 |
| Python | pysrc2cpg (JavaCC grammar) | ~7.9k | 56 | yes (`.../pysrc2cpg/dataflow/DataFlowTests.scala`) | 2026-12-03 | 14 |
| Go | gosrc2cpg (goastgen binary) | ~3.4k | 44 | yes, 10 files in `.../go2cpg/dataflow/` | 2026-12-03 | 21 |
| Java | javasrc2cpg (source), jimple2cpg (bytecode) | ~9.9k | 75 | yes (`.../javasrc2cpg/querying/dataflow`) | 2026-12-04 | 21 |
| Rust | rust2cpg (rust_ast_gen binary) | ~3.8k | 38 | **none found** (no `reachableBy` or dataflow string in `rust2cpg/src`) | 2026-12-08 | at least 100 (API page cap) |

Line and file counts are my `wc` and `find` on the clone. Commit counts are from `gh api repos/joernio/joern/commits?path=...&since=2026-09-08`. The API caps a page at 100.

Findings:
- Rust frontend: its oldest commit in the newest 100 is 2026-09-11, so it is under heavy new development. Its pipeline at this commit is `AstCreationPass`, `RustTypeNodePass` and `RustConfigFileCreationPass` (`Rust2Cpg.scala`). There is no type-recovery pass, and I found no dataflow test. Judgement [A]: usable for AST and call graph exploration, not trustworthy for Rust dataflow yet.
- Type-recovery passes exist for JS, Python, Java, Kotlin, Ruby and PHP (`x2cpg/.../frontendspecific/*`). I found none for Go or Rust. [V]
- Python README admits gaps: no named-parameter support, an incorrect instance argument for calls like `x.func`, no `__getattr__` / `__setattr__` handling (`pysrc2cpg/README.md`). [V]
- jssrc2cpg skips these directory names by default: `node_modules, venv, docs, test, tests, e2e, e2e-beta, examples, cypress, jest-cache, eslint-rules, codemods, flow-typed, i18n, vendor, www, dist, build` (`jssrc2cpg/.../utils/AstGenRunner.scala:20-48`). A TS project whose source lives under `build/` or `www/` would silently yield no code unless the exclude is overridden. [V]
- Commit `13312f9b` (2026-12-03) stops every frontend entering hidden folders such as `.git` and `.cache`, even with `--no-default-exclude`. [V]
- Several frontends need a native helper binary (JS astgen, goastgen, rust_ast_gen), resolved from an env var, `PATH` or the bundle (`jssrc2cpg/README.md`). Packaging impact is in section 8. [V]

### privado-core [V unless noted]

- Scala 3.4.1, sbt build (`build.sbt`). It pulls Joern frontends as libraries (`javasrc2cpg`, `pysrc2cpg`, `rubysrc2cpg`, `kotlin2cpg`, `gosrc2cpg`, `csharpsrc2cpg`, `c2cpg`, `jssrc2cpg`) at `joernVersion = "0.1.18"` from the resolver `maven.pkg.github.com/Privado-Inc/joern`, a private-fork package registry (`build.sbt`). That fork's last commit is 2025-05-22. It is not upstream Joern v4.x.
- `ScanProcessor.scala:106-260` dispatches by detected language to Java, JavaScript, Python, Ruby, Go, Kotlin, C#, PHP, C. There is no Rust. TypeScript is handled through the JavaScript path.
- Docs contradict the code. The README says "We support Java and Python in GA... Support for JS/TS is coming soon" (`privado/README.md:10`), and `docs/README.md:65` says "Java is the first language we support." [VC] I did not test which languages work end to end.
- privado-core reads dataflow in-process with `sinks.reachableByFlows(sources)` using Joern's `EngineContext` (`dataflow/Dataflow.scala:73-131`). [V]
- Maintenance: latest release tag `v1.1.206` (2024-08-28). `main` head 2024-08-29, `dev` head 2024-11-21, 60 branches. The 2025-2026 activity visible on the `privado` repo is rule additions (e.g. MCP rule, 2025-10-31) and one CI commit on 2026-10-14. The GitHub `pushed_at` of privado-core is 2026-10-22, but no commit on `main` or `dev` is that recent. I did not identify what was pushed (probably another branch). Verdict: **effectively unmaintained for the engine, lightly maintained for rules.**

## 5. How to drive Joern from outside [V]

- `joern --script file.sc --param k=v` runs a script and exits (`console/.../BridgeBase.scala:60-90`). It also has `--import`, `--runBefore`, `--runAfter`, `--dep` (Maven coordinates).
- `joern --server [--server-host H --server-port P --server-auth-username U --server-auth-password P]` starts an HTTP server (`BridgeBase.scala:163-183`, `:485`). Per https://docs.joern.io/server/: `POST /query` with `{"query": "..."}` returns a `uuid`; `GET /result/<uuid>` returns `success`, `stdout`, `stderr`; a WebSocket at `/connect` pushes completed uuids; a `/query-sync` example also exists. The docs say it gives remote interpreter access without sandboxing, so it is not a security boundary. Bind to localhost, set auth, never expose it.
- Binaries in the repo root: `joern-parse` (build a CPG, `--language`, `--list-languages`), `joern-export`, `joern-flow`, `joern-scan`, `joern-slice`, `joern-vectors` (`joern-cli/src/main/scala/io/joern/joerncli/`).
- Export (`JoernExport.scala:30-60`): Dot, Neo4jCsv, GraphML, GraphSON. Non-dot formats only support representations `all` and `cpg`. Representations: Ast, Cfg, Ddg, Cdg, Pdg, Cpg14, Cpg, All.
- `joern-slice` produces data-flow and usage slices (`dataflowengineoss/.../slicing/DataFlowSlicing.scala`, `UsageSlicing.scala`). I did not read their output schema in detail. [unverified]
- Query language: a Scala DSL (CPGQL) over the graph, run through a Scala REPL. The CPG schema is published at https://cpg.joern.io (linked from `README.md`). [V]
- Since v4.0.0 the graph storage is flatgraph, not overflowdb (`README.md`, `changelog/4.0.0-flatgraph.md`). [V]

Practical driver for a Rust core: spawn `joern-parse` per repo, then `joern --script` with a Scala script that prints JSON, or keep one `joern --server` on localhost and `POST /query`. Judgement [A]: the script route is the more stable contract, since the server is a REPL that returns stdout text and must be parsed.

## 6. Taint and dataflow definition [V: `dataflowengineoss/`]

- Sources and sinks are not built in. The user supplies them as CPGQL traversals, then calls `sink.reachableByFlows(source)`. The engine is a reaching-definitions-based, backward, interprocedural solver with tasks and a path cache (`queryengine/Engine.scala`, `TaskSolver.scala`, `TaskCreator.scala`, `passes/reachingdef/`).
- `EngineConfig` defaults (`Engine.scala:321-325`): `maxCallDepth = 4` (documented as "the k-limit for calls and field accesses"; -1 means unbounded per `TaskCreator.scala:23`), `maxArgsToAllow = 1000`, `maxOutputArgsExpansion = 1000`, path cache shared between tasks.
- Semantics for external calls: `DefaultSemantics` (`DefaultSemantics.scala:13-19`) is `operatorFlows ++ cFlows ++ javaFlows`. It models operators, C and Java library calls only. There are no default flow semantics for JS, Python, Go or Rust library functions. Calls to methods with a body in the CPG are followed. Calls to unmodelled external methods rely on frontend/type-recovery naming plus semantics you add, via `FullNameSemantics` (`semanticsloader/`). I did not trace the exact default for an unmodelled external call (taint dropped or propagated), so verify on a real sample before relying on it. [unverified]
- Framework awareness: none in the engine. The bundled scanner queries in `querydb/.../scanners/` cover android, c, ghidra, java (SQLi, XSS, crypto, SpEL), kotlin and php only. No JS, Python, Go or Rust queries. [V]
- Implication: for TS, Python and Go, expect to write our own source/sink/semantics definitions (for example for Express, Django, GORM). That work is exactly what privado's rules attempt (below).

## 7. What privado-core adds [V]

- Rules are YAML under `privado/rules/`: `sources/` (about 20 category files, personal-data elements with regex `patterns`, `sensitivity`, `isSensitive`, and a `tags: law: GDPR` field), `sinks/` (storages, third_parties, leakages, internal_apis, miscellaneous; patterns match fully qualified method names), `collections/`, `policies/`, `threats/`. The `rules/sinks/storages` directory has about 75 entries. Docs: `privado/docs/customizing-privado/*.md`.
- Output: `.privado/privado.json` with metadata plus sources, processing, dataFlow (third_parties, leakages, storages, internal_apis, miscellaneous), collections and violations. Each path has `pathId` and a list of nodes with `fileName`, `lineNumber`, `columnNumber`, `excerpt` (`docs/getting-started-with-privado/understanding-privado.json/data-flow.md`). This is close to the evidence shape AppIntel wants. [V]
- Source detection is regex on identifier names. That gives high recall and many false positives, and it is an inference, not a verified fact. Under AGENTS.md's epistemic rules those hits must stay "observed name match", not "personal data". [A]
- The privado CLI is a Docker wrapper that pulls an image and mounts the repo (`privado/docs/tutorials/command-reference.md`). [VC/V]

## 8. Operational needs

- JDK 21 (`joern/README.md` Requirements: "other versions might work, but have not been properly tested"). [V]
- Distribution: platform zips for linux/macos/windows on x86_64 and arm64, built daily (`README.md` Releases). Docker images `ghcr.io/joernio/joern:master` and an Alma 8 variant. [V]
- The launcher sets `-XX:+UseG1GC -XX:CompressedClassSpaceSize=128m -XX:+UseStringDeduplication` and no `-Xmx` (`joern-cli/src/universal/joern`). Heap is JVM default (a fraction of machine RAM) unless we set it. [V]
- **Documented run times and memory on mid-size repos: not found** in the repo or the docs pages fetched. Not verified. A measurement ticket (a prototype ticket, run on a few real repos) is needed. [unverified]
- Native helper binaries for JS, Go and Rust frontends (see section 4). They come inside the Joern zip distribution. [A: not checked which are bundled in the release zip]
- privado-core needs JDK 18 in its Dockerfile, and Go 1.21 plus several toolchains at build time (`Dockerfile`). [V]

## 9. Licenses and consequences

| Component | License | Consequence |
|---|---|---|
| Joern | Apache-2.0 | Commercial use and bundling allowed. Keep LICENSE/NOTICE. Calling it as a separate process from a Rust binary has no copyleft issue. [V] |
| Joern dependencies | not audited | A full dependency license audit is needed before redistribution (e.g. Ghidra frontend, Soot/jimple). [unverified] |
| privado-core | LGPL-3.0 (`COPYING`, `COPYING.LESSER`). `build.sbt` says `licenses := Apache-2.0`, which contradicts the repo license files. | Treat as LGPL-3.0. Running it as a separate process is allowed. Static linking or modifying it brings LGPL obligations. The build-file mismatch should be asked of the owner. [V] |
| privado (CLI docs, rules) | LGPL-3.0 | Same. |
| privado `rules/` | `rules/LICENSE` is a "Commons Clause" License Condition v1.0 on top of "LGPL 3.0": the license does not grant the right to "Sell" the software, where Sell includes providing "a product or service whose value derives, entirely or substantially, from the functionality of the Software" for a fee. | Commercial use of the rules is restricted. **Do not copy or ship these rules in a paid product without legal review.** Reading them for design inspiration is fine. [V; legal interpretation is an assumption] |
| privado-cli | LGPL-3.0, last push 2024-03-19 | Not needed. |

Shipping Joern beside a Rust binary (separate JVM process, bundled zip) is permitted by Apache-2.0 [A: not a legal opinion]. Expect to ship or require a JDK 21 as well.

## 10. Documented limits and risks

Limits stated in the source or docs:
- Dynamic languages: Python README gaps above. The engine's `maxCallDepth=4` is a bounded-precision trade-off. Dynamic dispatch, `getattr`, decorators, monkey-patching and eval are not modelled [A, from the frontend design; not confirmed with a test].
- ORMs and frameworks: no framework models in the engine or the shipped scanners for TS/Python/Go (section 6). Privado adds sink patterns for ORMs and SDKs (GORM, Hibernate, JDBC, and others) as regex on method names. [V]
- Async and message queues: I found no model of queues, event buses or async hand-off in `dataflowengineoss` (search for "queue" and "kafka" found nothing relevant, not exhaustively). Flows into and out of a broker will be cut. [A]
- Cross-service and cross-language: the engine works on one CPG, one language per `joern-parse` run (`--language` picks one frontend; the default guess uses the most common file type, per https://docs.joern.io/frontends/). HTTP calls between services are not linked. Any cross-service graph must be built by AppIntel from route and client facts, not by Joern. [V for the guess rule; A for the rest]
- JS/TS default ignore list (section 4) can hide real source.
- `joern --server` is unsandboxed and runs arbitrary Scala. Never feed it text from the analysed repo, and never expose it. [V per docs]
- Version churn: Joern releases daily (`v4.0.705`). Pin a version and re-run our acceptance samples on each upgrade. [V]
- Joern results are static over-approximations or under-approximations. They are "tool-derived, unverified" evidence under AGENTS.md, never proof of compliance.

## 11. Evidence links

- https://github.com/joernio/joern (commit above); `README.md`, `build.sbt`, `console/.../BridgeBase.scala`, `dataflowengineoss/.../queryengine/Engine.scala`, `DefaultSemantics.scala`, `joern-cli/frontends/jssrc2cpg/.../AstGenRunner.scala`, `joern-cli/frontends/rust2cpg/.../Rust2Cpg.scala`
- https://docs.joern.io/server/ and https://docs.joern.io/frontends/ (fetched 2026-12-08)
- https://cpg.joern.io (CPG spec, linked from README, not fetched)
- https://github.com/Privado-Inc/privado-core (`build.sbt`, `ScanProcessor.scala`, `Dataflow.scala`, `COPYING.LESSER`)
- https://github.com/Privado-Inc/privado (`README.md`, `rules/LICENSE`, `rules/sources/*.yaml`, `docs/`)
- https://github.com/Privado-Inc/joern (fork)
- https://docs.joern.io/dataflow/ returned 404, so I found no official dataflow docs page there.

## 12. Recommendation

1. Use upstream Joern as an external, version-pinned process behind a Rust adapter (script mode first, server mode only on localhost with auth). Tier by language: Java, JS/TS and Python first; Go next with extra testing; Rust only for AST and call-graph facts until dataflow tests exist upstream.
2. Do not adopt privado-core. Its engine side is stale (Joern fork, 2024 `main`), LGPL-3.0, and Docker/JVM-bound. Its rules are restricted by Commons Clause.
3. Treat Joern output as observed, tool-derived facts with file and line spans. Add AppIntel's own GDPR source/sink/semantics definitions, informed by privado's rule structure.
4. Build cross-service and cross-language linking in AppIntel itself.
5. Before committing: run a measurement prototype (see uncertainty list).

## 13. Remaining uncertainty

- Run time and memory on mid-size repos (none documented in what I read). Needs a measurement prototype.
- How Joern treats an unmodelled external call in its default taint (dropped or propagated), for JS/Python/Go.
- Real-world accuracy of the Go and Rust frontends. Rust dataflow had zero tests at the commit read.
- Which helper binaries (astgen, goastgen, rust_ast_gen) ship inside the release zips, and their licenses.
- Whether privado-core actually works end to end for JS/TS and Go today, and what was pushed to privado-core on 2026-10-22.
- Legal reading of the Commons Clause on the privado rules, and the Apache-2.0 vs LGPL mismatch in privado-core's `build.sbt`.
- Joern dependency license audit for redistribution.
- Output schema of `joern-slice`, and whether `/query-sync` is a stable endpoint.
