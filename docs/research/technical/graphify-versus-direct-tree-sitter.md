Status: draft
Date: 2026-12-09
Ticket: [#42 Graphify versus direct tree-sitter and ast-grep: accuracy and integration cost](https://github.com/danielrispler/appintel/issues/42)

# Graphify versus direct tree-sitter: accuracy and integration cost

Marks: **[V]** verified by a measurement or a source read in this work (file, command or result file given), **[VC]** vendor claim, **[A]** assumption or inference, **[P]** proposal. Scripts and raw results are in `prototypes/structural-extraction/` (its `README.md` lists them). Nothing from the analysed repositories was executed; they were only parsed. Graphify ran only with `--code-only`, `GRAPHIFY_BACKEND=none` and the API-key variables unset.

## Correction (2026-12-10, decision 0014)

A review (`../../reviews/2026-12-10-audit-assessment.md` §3) found that the headline below overstates the direct route and that several limits were not tested. The original text is kept. TypeScript extraction is re-measured by "E2: TypeScript extraction substrate" (#76). Decision 0014 also reopens decision 0003 for the TypeScript substrate and defers Go.

- **Held-out precision belongs in the headline.** On the held-out files, the direct route's call precision was below Graphify's:
  - TypeScript: 0.93 against 1.00;
  - Go: 0.95 / 0.86 (precision / recall) against Graphify's 1.00 / 0.88.

  "Matched or beat Graphify" holds for main-sample definitions and imports, not for held-out calls (section 5.2). [V: section 5.2 table]
- **Go recall rested on a name-uniqueness heuristic.** The direct route resolves a method call when the method name is unique among the imported packages. On the held-out set that rule produced false edges such as `ctx.Done()` → `scramClient.Done` (section 5.2). [V]
- **Calls to external targets were not scored.** Edges to targets outside the repository were dropped from both sides (section 4; `compare.py:64`). Accuracy on library and SDK calls, which matter for personal-data sinks, is unmeasured. [V: code]
- **The reference was seeded from the tools' union.** Section 8 states this. It biases recall upward for both tools. [V]
- **Identity uniqueness was never tested.** `identity_check.py:58` computes duplicates as `len(a) - len(set(a))` where `a` is already a set, so the count is always 0. Section 5.4 tests stability across runs and edits, not uniqueness. [V: code]
- **Module resolution was not measured.** `direct_extract.py` has no tsconfig `paths` alias or re-export resolution, and none was scored. saas-starter imports through `@/` aliases (assessment §3), so the import and call figures here do not carry over to the evaluation stack. [V for the code; the saas-starter pattern is from the assessment]

## Short answer

**On the measured samples, a direct tree-sitter extractor of about 380 lines matched or beat Graphify on definitions, imports and calls in TypeScript and Python. Graphify was ahead on Go calls, because it uses receiver types.** Neither route resolves calls whose target depends on a type the code does not spell out, such as an Angular service injected with `inject()`. That was 13 of the 28 TypeScript calls in the main sample. [V, sections 5.1 and 5.2]

- **Definitions:** both routes found all 145 in the main sample at the exact start line. On held-out files, Graphify missed 4 object-literal setters in a Sequelize model; one of them is the setter that hashes the password. [V]
- **Imports:** Graphify missed 15 of 87 TypeScript import statements in the main sample and 32 of 105 on held-out files. The misses cluster on `@angular/material/*`, `rxjs` and similar packages, and the root cause was not found. It also mapped the npm package `ng-gallery` to a test mock file. It missed function-local Python imports. The direct route found every one. [V]
- **Calls:** in Python, Graphify recorded functions passed as values (callbacks, list items, `return wrapper`) as calls, for a precision of 0.77. It also missed calls made from top-level code, such as `if __name__ == "__main__": main()`. In Go it resolved methods through receiver and interface types, which a name-based resolver cannot do. [V]
- **Location:** Graphify keeps one edge per (caller, callee) pair, with the line of the first call. In the sample, 135 resolved call sites collapsed to 93 edges, so 31% of call sites have no location of their own. It records no column and no end line. [V]
- **Identity:** in both routes, identity is the path plus the name. In Graphify, IDs were identical across two runs and survived a line shift. They changed on a rename or a file move, as the direct route's do. Graphify's IDs are also lowercased and lossy, and the project says they change when its extractor rules change. [V for the runs; VC for the version churn]
- **Cost:** Graphify brings about 40 languages without per-language work from us. It also brings a Python 3.11+ runtime with 33 pinned packages, a pre-1.0 project with five releases in one week, and an LLM path we must keep switched off. The direct route costs roughly one query block and one resolver module per language, written and maintained by us, inside the Rust process. [V for the counts; A for the estimate]

**Recommendation [P]:** in the PoC, take definitions, imports and call sites from our own tree-sitter integration in Rust, with exact ranges and identities we define. Resolve calls by name and import first. For type-dependent calls, plan a semantic source per language (the SCIP indexers from research #3), not Graphify. Keep Graphify as an optional, offline cross-check, and as a fallback for languages outside the PoC set. The user's condition for choosing Graphify was adequate accuracy and a real advantage over direct integration. Neither held on TypeScript or Python imports and calls. It held only for Go calls, by a narrow margin (section 9).

## 1. Question

In the PoC, should structural extraction (definitions, imports and calls) come from Graphify, or from AppIntel's own direct integration of tree-sitter or ast-grep? The user prefers Graphify, provided its accuracy is adequate and it offers a real advantage over direct integration (ticket #42 and its scoping comment). The answer feeds #15 (analysis engine) and #19 (knowledge model).

## 2. Alternatives

| Route | Meaning |
|---|---|
| Graphify | Run `graphify extract --code-only` per commit as a subprocess. Read `graph.json` and import the relevant facts (decision 0001: code graphs stay in their engines; only needed facts are imported, with stable identity) |
| Direct tree-sitter | The Rust `tree-sitter` crate and grammar crates in-process, our own queries per language, and our own resolver |
| Direct ast-grep | The same grammars through `ast-grep-core` patterns. Not measured separately: it is a convenience layer over the same parse trees (`structural-matching-and-taint-tools.md` §4.2), and it changes neither accuracy nor resolution |

## 3. Repositories and versions

| Item | Version | Note |
|---|---|---|
| OpenTelemetry demo (polyglot) | commit `449b6a4a4761e71848a6e70230a30022c48c7d09` (`main`) | Clone at `prototypes/storage-bench/data/real-src/otel-demo` (not committed) |
| OWASP Juice Shop (TypeScript) | commit `bbcf269708853b5b0456566e66f812e9104117cc` (`master`) | Clone at `.../real-src/juice-shop` |
| Graphify | `graphifyy` 0.9.128 (`graph.json` `graphify_version`) | Source read in `graphify-and-flatgraph-reuse.md` at `b2d70c5`. Existing outputs under `.../data/graphify-out/<repo>/` were built with `code_only: true` (`.graphify_build.json`). A fresh run on a copy of Juice Shop gave the same 5,600 nodes and 11,215 edges |
| py-tree-sitter | 0.25.2 | Grammars: `tree-sitter-typescript` 0.23.2, `-go` 0.25.0, `-python` 0.25.0. These are the wheels Graphify pins, so both routes parse with the same grammars |

## 4. Method

**Languages:** TypeScript, Go and Python. Java and C# were not measured.

**Sampling rule** (`sample.py`): eligible files are source files of the language that are not tests, not generated (protobuf, `*_pb2.py`, `.d.ts`) and not vendored, with 30 to 300 lines. They are ordered by `sha1("<repo>/<path>")`, and the first N are taken. TypeScript: 6 from Juice Shop and 4 from the OTel demo frontend. Go: only 6 OTel demo files qualified (all hand-written non-test Go files under 300 lines, including two OpenFeature-generated `flags_gen.go`). Python: 10 from the OTel demo. In total 26 files: 947 TypeScript lines, 708 Go lines and 1,458 Python lines.

**Fact definitions** (`reference.json`, field `_doc`):
- A *definition* is a function, method, class, interface, type alias, enum, Go type, or a `const` bound to an arrow or function expression. It matches when name and start line match. Variables and styled components that Graphify also records are scored as neutral.
- An *import* is one import statement, keyed by its start line. Graphify edges are mapped to the statement whose line range contains them. Separately, the target is checked: the in-repo file (or Go package directory), or external.
- A *call* is one resolved in-repo call edge (caller, target file, target name), deduplicated per pair because that is Graphify's granularity. Top-level code is the caller `<module>`. Applying a decorator counts as a call. Passing a function as a value does not, and neither does a Go type conversion. Graphify edges to external nodes (for example `logging`) are dropped from both sides. Each reference call is tagged `name` (resolvable from names and imports) or `type` (needs the receiver's type).

**Reference:** for each file, the union of both tools' facts was printed (`show_union.py`). I then read the whole file, accepted or rejected each item, and added what both had missed (for example the 7 injected-service calls in `login.component.ts`). One annotator only.

**Two rounds for the direct route:** v1 is the extractor as first written. After scoring, three generic fixes were applied, then frozen:
1. A Go receiver that is a package alias never falls back to method-name matching.
2. A Go call to a type name is a conversion, not a call.
3. In TypeScript, a variable declarator is a caller only if it binds a function.

Both rounds are reported. **Held-out check:** 12 further files (the next 6 TypeScript files in the same order, both Go `main.go` files of 558 and 726 lines, and the 4 remaining eligible Python files), scored without any further change to the direct route. Items both tools report were assumed correct, and 13 of them were spot-checked, all correct. Every disagreement was read and judged (`results/holdout-adjudication.txt`). What both tools miss is not counted, so held-out recall is an upper bound for both.

**Identity:** Graphify ran twice on a copy of `src/checkout` and `src/chatbot` and the node IDs were compared. Then three edits were made to a copy: three lines inserted at the top of `money.go`, `validNanos` renamed, and `opamp.py` moved to `opamp_client.py`. The run was repeated and compared (`identity_check.py`). The direct route's `path::qualified-name` identities went through the same edits.

## 5. Findings

### 5.1 Main sample (26 files, hand-checked) [V]

Source: `results/results-v1-first-pass.txt` and `results/results-v2-after-fixes.txt`. P = precision, R = recall, (TP / found / reference).

| Lang | Fact | Graphify P | Graphify R | Direct v1 P | Direct v1 R | Direct v2 P | Direct v2 R |
|---|---|---|---|---|---|---|---|
| TS | definitions (name + line) | 1.00 | 1.00 (29/29/29) | 1.00 | 1.00 | 1.00 | 1.00 |
| TS | imports (statement) | 1.00 | **0.83** (72/72/87) | 1.00 | 1.00 | 1.00 | 1.00 |
| TS | import target correct | 0.99 (71/72) | | 1.00 | | 1.00 (87/87) | |
| TS | calls, all | 0.88 (15/17) | **0.54** (15/17/28) | 0.87 (13/15) | 0.46 | 1.00 (15/15) | 0.54 |
| TS | calls, `name` kind only | | 1.00 (15/15) | | 0.87 | | 1.00 |
| Go | definitions | 1.00 | 1.00 (42) | 1.00 | 1.00 | 1.00 | 1.00 |
| Go | imports and targets | 1.00 | 1.00 (42) | 1.00 | 1.00 | 1.00 | 1.00 |
| Go | calls, all | 1.00 (31/31) | 0.97 (31/32) | **0.78** (32/41) | 1.00 | 1.00 (32/32) | 1.00 |
| Py | definitions | 1.00 | 1.00 (74) | 1.00 | 1.00 | 1.00 | 1.00 |
| Py | imports | 1.00 | 0.97 (86/86/89) | 1.00 | 1.00 | 1.00 | 1.00 |
| Py | calls, all | **0.77** (40/52) | 0.85 (40/52/47) | 1.00 | 0.98 (46/47) | 1.00 | 0.98 |

What drives the differences [V, per-file diff at the end of the result files]:
- **Graphify, TypeScript imports:** in `login.component.ts` it has no import edge for 8 of 24 statements (`@angular/forms`, four `@angular/material/*`, `rxjs`), and in `photo-wall.component.ts` none for 5. It resolved `ng-gallery` (an npm dependency, `frontend/package.json:56`) to `frontend/src/mocks/ng-gallery.ts`, and from there made a false call edge `populateSlideshowFromFeedbacks → addImage`.
- **Graphify, Python calls:** it records functions passed as values as calls. Examples: `get_tool_list → empty_cart` and five more, which are list items; `launch → respond`, a callback; `count_tool_call → wrapper`, a `return`; `registry_revisions → revision`, a `pool.map` argument; and two assignments (`patch_vcr.py:34`, `:245`). It misses calls made from top-level code (all 7 in the sample), and function-local imports (`patch_vcr.py:216-217`). It also matched names from the agent's `src.agents.tools` import to `src/shared/tools.py`, which a Dockerfile copies into place (`src/agent/Dockerfile:19`). The match is right only because of the build step, and it is used only by those false calls.
- **Graphify, TypeScript:** it reported `observeMetrics → test/api/helpers/auth.ts::register`, a name collision with a local `const register`.
- **Direct v1, Go:** `fmt.Errorf` was matched to the in-repo method `opAMPLogger.Errorf` (5 false edges), `x.ClientConversation.Step()` to `scramClient.Step`, and the conversion `stringer("...")` counted as a call. **Direct v1, TypeScript:** a `const version = utils.version()` declarator was taken as the caller. Each of these was one generic rule, fixed in v2.
- **Both routes, TypeScript:** 13 of 28 reference calls go through injected Angular services, for example `this.userService.login(user)` to `UserService.login` (`frontend/src/app/Services/user.service.ts:44`). Neither route resolves them.
- **Graphify, Go:** it resolves `m.GetNanos()` on `*pb.Money` to `Money.GetNanos` in the generated `demo.pb.go` and marks it `INFERRED`. The direct route reaches the same edges only because each of those method names is unique among the imported packages.

### 5.2 Held-out files (12 files, disagreements judged) [V, `results/holdout-adjudication.txt`]

| Lang | Fact | Graphify P / R | Direct v2 P / R |
|---|---|---|---|
| TS | imports | 1.00 / **0.70** (73 of 105) | 1.00 / 1.00 |
| TS | definitions | 1.00 / 0.89 (32 of 36) | 1.00 / 1.00 |
| TS | calls | 1.00 / 0.75 (21 of 28) | 0.93 / 0.93 (26 of 28, 2 false) |
| Go | definitions, imports | full agreement (42 definitions, 74 imports) | same |
| Go | calls | **1.00 / 0.88** (38 of 43) | 0.95 / 0.86 (37 of 43, 2 false) |
| Py | imports | 1.00 / 0.96 (23 of 24) | 1.00 / 1.00 |
| Py | calls | 1.00 / 0.63 (5 of 8) | 1.00 / 0.88 (7 of 8) |

- Graphify missed 28 of the import statements in `frontend/src/main.ts`, `import * as security from '../lib/insecurity'` in `models/user.ts:18`, and the four `set (...)` property setters in `models/user.ts`. Because of these misses it has no edge to `security.hash` or the sanitisers, the calls that hash passwords and sanitise user input. For a GDPR tool, this is the kind of fact that matters.
- In Go, Graphify resolved calls the direct route cannot reach: `req.GetEmail()` to `PlaceOrderRequest.GetEmail` (where `GetEmail` exists on two types), and calls through gRPC client interfaces such as `cs.cartSvcClient.GetCart` to `cartServiceClient.GetCart`. The direct route's unique-name rule found 5 other correct method edges. It also produced 2 false ones: `ctx.Done()` matched the in-repo `scramClient.Done`.
- In Python, Graphify inferred the type of a local variable (`agent = Agent(); agent.launch()`), and again missed calls from top-level code.

### 5.3 Location precision [V, `results/location-stats.txt`]

| | Go | Python | TS |
|---|---|---|---|
| Call sites, all (direct) | 183 | 498 | 262 |
| Call sites resolved in-repo | 46 | 74 | 15 |
| Distinct (caller, target) edges | 32 | 46 | 15 |
| Lines holding more than one call | 31 | 75 | 47 |

- Graphify gives one edge per (caller, callee) pair, with the start line of the first call (`L<n>`). Here, 135 resolved call sites became 93 edges, so 42 call sites (31%) have no location of their own. Of all call sites, 347 of 943 (37%) share their line with another call, so a start line alone cannot tell them apart. The direct route keeps every site with line and column. Its definitions carry start and end lines and the column.
- Definition start lines agreed exactly between the two routes for every matched definition, including decorated Python functions, where both use the `def` line.

### 5.4 Identity [V, `identity_check.py`]

- Two Graphify runs on the same tree gave identical outputs: 260 nodes and 480 edges, all IDs equal. A fresh run on Juice Shop reproduced the stored graph's counts exactly.
- After the edits, 241 of 260 IDs were unchanged. Eleven nodes kept their ID with a new line, which covers the line shift. Nineteen IDs changed: the renamed function and the moved file's 18 nodes. The direct route's identities changed for exactly the same reasons (100 of 118 unchanged, 18 changed). With identity built from path and name, both routes behave the same way.
  - **Correction (2026-12-10, decision 0014):** this covers stability only. Whether identities are unique was never tested: `identity_check.py:58` counts duplicates on a set, which always gives 0.
- Differences that remain: Graphify IDs are casefolded and punctuation-normalised (`src_checkout_money_money_isvalid`). Collisions get a hash salt. The project documents that a cache-schema change requires a full rebuild "with old IDs" (`graphify-and-flatgraph-reuse.md` §4.3). [VC] With the direct route, AppIntel defines the identity (path, kind, qualified name, receiver type) and its stability is under our control. [A]

### 5.5 Speed [V, single runs, not a benchmark]

On the full Juice Shop copy (931 code files), Graphify `extract --code-only` took 3.8 s of wall time (9.8 s of CPU time across processes). The direct Python script, indexing every TypeScript file on a single thread, took 5.2 s. Speed does not decide between the routes. A Rust implementation would be faster. [A]

## 6. Integration and maintenance cost

| | Graphify | Direct tree-sitter (Rust) |
|---|---|---|
| Languages covered | About 40 [VC]. All five AppIntel targets have pinned grammars [V] | Those we write. The grammar crates exist for all five [V, #3] |
| What we write per language | An importer from `graph.json` to our facts, written once and shared (the projection here is 62 lines). Workarounds for its misses, or acceptance of them | One query block (10 to 25 lines per language here), resolution rules (about 150 shared lines here), tests. A production estimate is a few hundred lines per language [A] |
| What we write per framework | The same as the direct route. Graphify has no route, handler or injection model (`graphify-and-flatgraph-reuse.md` §4.4) | Framework queries (routes, DI, ORM), needed in either route |
| Type-dependent calls | Partly: Go receiver and interface types, Python constructor-typed locals. Not TypeScript DI [V] | None in this prototype. To be added from a semantic source (SCIP per language, #3) [P] |
| Runtime in a Rust core | Python 3.11 to 3.14 plus 33 pinned packages (`gvenv-freeze.txt`). A subprocess per commit; read a 5 to 7 MB `graph.json` and apply the arc-direction rule [V] | In-process crates, no second runtime [V, #3] |
| Size we depend on | About 121k lines of Python. `extract.py` and `extractors/engine.py` alone hold 31k, `resolution.py` 6.2k [V, `wc -l`] | The tree-sitter runtime and grammars, which are also what Graphify uses underneath |
| Licence | Apache-2.0, with MIT for earlier parts [V, #22] | MIT [V, #3] |
| Release cadence | Pre-1.0. Five releases between 2026-11-30 and 2026-12-07; extractor rule changes alter IDs [V, #22] | Grammar releases are slow (the TypeScript grammar's last commit was 2025-01-30) [V, #3] |
| LLM-backend risk | `extract` defaults to "AST + semantic LLM" with "whichever API key is set" (CLI help). Safe only with `--code-only` or `GRAPHIFY_BACKEND=none` pinned in every call [V] | None |
| Failure mode | Silent: the misses in 5.1 and 5.2 carry no marker. The facts it does emit carry `EXTRACTED` or `INFERRED` [V] | Our bugs, visible in our tests [A] |

## 7. Reusable parts

- `prototypes/structural-extraction/direct_extract.py`: the query blocks and the order of resolution rules, as a starting point for the Rust module. [P]
- `reference.json` and `sample_holdout.json`: a small reference set for regression tests of whichever extractor is built. [P]
- Graphify's `INFERRED` marking on type-inferred edges, and its approach to Go dispatch (`go_dispatch.py`, `interface_dispatch.py`), as design references if we write Go resolution ourselves. Read for ideas; not reused as code. [P]
- Graphify as an offline cross-check: if both routes disagree on an edge, flag it for review. [P]

## 8. Limits and risks of this measurement

- One annotator (an agent), and the reference was seeded from the union of the two tools' outputs before each file was read in full. That can hide facts both tools miss: the injected-service calls were caught, others may not have been. [A]
- The direct route had one round of fixes after seeing the main-sample scores. The held-out set exists to measure that. On it, the direct route still produced 4 false calls. [V]
- Held-out recall counts only facts at least one tool found. Agreed items were assumed correct; a spot-check of 13 found no error. [V for the spot-check]
- Only 6 hand-written Go files under 300 lines exist in the OTel demo, so the Go main sample is small. The held-out Go files carry most of the Go evidence. [V]
- Calls are keyed by target file and name, not by fully qualified method. Two methods with the same name in one file (for example `GetEmail` on two request types in `demo.pb.go`) count as one target. I confirmed by hand that Graphify picked `PlaceOrderRequest.GetEmail`. [V]
- The direct route was written in Python against the same grammars. Rust bindings give the same trees [A], but Rust effort was not measured.
- Graphify 0.9.128 only. Later releases may fix the import misses. [A]

## 9. Evidence

- Results: `prototypes/structural-extraction/results/` (`results-v1-first-pass.txt`, `results-v2-after-fixes.txt`, `holdout-adjudication.txt`, `location-stats.txt`), with per-file differences.
- Reference: `prototypes/structural-extraction/reference.json`. Samples: `sample.json`, `sample_holdout.json`.
- Graphify CLI help, from the `graphify` binary of v0.9.128: the `extract` default backend and `--code-only`. Run logs show "--code-only: skipping 3 non-code file(s) ... no LLM extraction".
- Earlier research: `docs/research/open-source/graphify-and-flatgraph-reuse.md` (IDs, locations, releases, licence), `docs/research/open-source/structural-matching-and-taint-tools.md` (tree-sitter, ast-grep, SCIP), decision `docs/decisions/0001-storage-postgresql-with-in-memory-graph-projection.md`.

## 10. Recommendation [P]

The user's condition for Graphify had two parts. Measured against it:

- **Adequate accuracy:** met for definitions, and for Go imports and calls. Not met for TypeScript imports (recall 0.83 and 0.70), Python call precision (0.77), or top-level calls in Python. The misses are silent, and some land on GDPR-relevant code: the password-hashing setter.
- **A real advantage over direct integration:** language breadth, and type-aware Go and Python resolution, which the direct prototype lacks. The direct route reached parity or better on every other fact type, with a few hundred lines per language.

The recommendation, for the user to decide:

1. Take definitions, imports and call sites in the PoC from a direct tree-sitter integration in Rust. Keep full ranges and our own identity: path, kind, qualified name and, for methods, the receiver type. This fits decision 0001, which imports only the facts it needs, with stable identity.
2. Resolve calls in two tiers. Tier one uses names and imports (this prototype). Tier two takes type-dependent calls from a semantic source per language. The SCIP indexers are the candidate from #3; adopting them needs their own measurement. Mark tier-two edges as inferred until verified.
3. Keep Graphify out of the critical path. It can serve as an optional, pinned, `--code-only` cross-check, or as a broad fallback for languages the PoC does not cover. Revisit if a later Graphify release fixes the TypeScript import misses and the value-as-call edges, or if the PoC needs many more languages before semantic resolution is in place.

This contradicts no recorded decision. Section 4.5 of `graphify-and-flatgraph-reuse.md` listed Graphify as a candidate extractor. This document measures that candidacy, and does not change decision 0001.

## 11. Remaining uncertainty

- Whether SCIP indexers close the TypeScript DI gap and the Go dispatch gap on these repositories, and at what setup cost. They need the project's toolchain. Unmeasured.
- Why Graphify drops certain TypeScript imports. Not found. Upstream may already know or have fixed it.
- Java and C#: not measured. Graphify ships dispatch modules for both (`java_dispatch.py`, `csharp_dispatch.py`), so its advantage there may be larger, as in Go. [A]
- The Rust effort per language: estimated, not measured.
- Recall of facts both tools miss, beyond the injected-service calls found here.
