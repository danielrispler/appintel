# Joern on representative repositories: which personal-data flows it finds, and at what cost

Status: draft. Date: 2026-12-09. Ticket: [#45](https://github.com/danielrispler/appintel/issues/45). Feeds #15, #16.

Marks: **[V]** verified (command, file or output named), **[A]** assumption or inference, **[P]** proposal, **[VC]** vendor claim. Prototype, scripts, labels: `prototypes/joern-flows/` (README there).

## Correction (2026-12-10, decision 0014)

A review of this work (`../../reviews/2026-12-10-audit-assessment.md` §2) found limits that the text below does not state. The original text is kept. Dataflow confirmation is re-measured by "E1: dataflow confirmation on Next.js, Express, Prisma and Drizzle" (#75), and the engine choice is reopened (decision 0014).

- **No negative pairs.** All 29 labels are positive flows (27 `visible`, 1 `framework`, 1 `exception`). The false-confirmation rate is therefore unknown, and "found" here does not mean "a confirmation can be trusted". [V: `labelled-flows.tsv`]
- **A confirmation may not touch the labelled variable.**
  - **The cause:** `verify.sc` matches source nodes by regex over the labelled line range, keeps every match, and reports the shortest flow from any of them (`verify.sc:38-47`). J4 had 71 matched source nodes.
  - **The example:** J4's 2-step confirmed path starts at `newPasswordInString`, not at the destructured `query.new` that the label names. [V: raw `verify-juice-shop-d4.jsonl`, section 9]
- **Hashing and sanitising are not distinguished.** `verify.sc` uses `DefaultSemantics()` (`verify.sc:28`), which passes values through calls it does not model. J2's confirmed path runs through `security.sanitizeSecure(...)` and is reported as a raw flow. A hashed password would be "confirmed" the same way. [V: `verify.sc`; J2 path in the raw verify output, section 9]
- **Receiver filter missing.** `flows.sc:51` keeps only arguments with `argumentIndex >= 1`, so receivers are excluded. `verify.sc:42` lacks that filter, so a sink can match the call's receiver. [V: code]
- **Path length.** The 20-step cap in section 5.2 was tested only in bulk mode. In targeted mode, C10 needed a 17-step path, close to that cap. [V: raw `verify-otel-checkout-d4.jsonl`, section 9]
- **Mostly single-file.** Only 1 of the 21 flows found (P5, `charge.js` to `index.js`) crosses files, and 27 of the 29 labels stay in one file. Cross-file behaviour is essentially untested. [V: raw verify output at depth 4, section 9; labels whose source and sink file are equal in `labelled-flows.tsv`]
- **OTel labels quarantined.** The 19 OTel labels (P*, C*, A*, E*) come from services in the OTel demo, an evaluation subject at the time. Decision 0014 removes the OTel demo from headline evaluation and quarantines these labels. The proposal in section 6 to seed the evaluation set with them is withdrawn.
- **No control.** Nothing measures Joern's value over a simple def-use pass (assessment §2).

## Short answer

- **Use Joern in the PoC as a targeted flow verifier for JS/TS, and for Go with a known gap. Do not use it as a bulk "find every flow" sweep whose output becomes claims.** [P]
- Targeted queries (one per hypothesised flow) found **9 of 9** code-visible labelled flows in juice-shop (TypeScript) and **12 of 19** in four otel-demo services. By language: JS 4/5, Go 7/10, C# 1/2, Ruby 0/2. Each miss traces to a specific frontend or engine gap (section 5.3). [V]
- Bulk sweeps (every source against every sink) report hundreds to thousands of distinct source-to-sink pairs. In manual samples, 0 to 50% of the unlabelled ones were true flows. The rest came from over-propagation through unmodelled calls, `ctx` and logger objects, and from spurious call links between unrelated code. [V]
- Cost is small at this scale. CPG builds take 2 to 12 s, peak RSS is at most 2.1 GB and `cpg.bin` files are at most 16.5 MB. A targeted query takes 10 to 260 ms at call depth 4. Each script run pays about 2.5 s of JVM start. A long-lived `joern --server` answers a targeted query in 70 to 120 ms over HTTP. Call depth 8 added no recall on juice-shop but cost 5 to 9 times more time and memory. [V]
- Locations map to a path relative to the CPG root, plus a start line and column. There is no end position. Line and column bases differ by frontend: C# lines are 0-based, and JS/TS and C# columns are 0-based. The adapter must normalise them. [V]

## 1. Question

Is Joern the dataflow engine for the PoC, and for which languages? On representative repositories, does it find the personal-data flows that matter (to logs, databases, outbound HTTP/gRPC, queues, third-party SDKs), at a cost the local CLI can carry? How are its results queried on demand and turned into AppIntel claims with stable locations (repo-relative path and line range)?

## 2. Alternatives considered

| Option | Status here |
|---|---|
| Upstream Joern v4.0.705 as an external process (CPG per language root, CPGQL `reachableByFlows`) | Measured (this document) |
| Opengrep / Semgrep-style taint, ast-grep | Not run. Compared on paper in `../open-source/structural-matching-and-taint-tools.md` |
| CodeQL | Not run; out of scope for this ticket |
| privado-core | Rejected in `../open-source/code-property-graph-engines.md` (stale, LGPL, forked Joern) |
| AST containment only (no dataflow) | Implicitly measured: 7 of the 28 code-visible labels are same-expression flows that an AST query alone would find (section 5.1) |

## 3. Repositories, versions and method

### 3.1 Inputs [V]

| Repository | Commit | What was analysed | Language / frontend |
|---|---|---|---|
| juice-shop/juice-shop | `bbcf269708853b5b0456566e66f812e9104117cc` | Whole repository without top-level dot-directories (backend, Angular `frontend/src`, `data/static/codefixes`); about 108k TS/JS lines | TypeScript, `jssrc` |
| open-telemetry/opentelemetry-demo | `449b6a4a4761e71848a6e70230a30022c48c7d09` | `src/payment` (220 lines, 3 files) | JavaScript, `jssrc` |
| same | same | `src/checkout` (5,814 lines in 10 files, mostly generated `genproto/`; `main.go` 726) | Go, `golang` (gosrc2cpg) |
| same | same | `src/accounting` (665 lines, 6 files) | C#, `csharpsrc` |
| same | same | `src/email` (121 lines, 1 file) | Ruby, `rubysrc` |

The services were chosen because they hold card number, CVV, email, user id and shipping address, and because together they cover four languages and every sink kind in scope (log, telemetry, database, HTTP, gRPC, Kafka, mail). Fraud-detection (Kotlin/Java) and shipping (Rust) were left out to keep within the time box. Sources were copied to a scratch directory and never built or executed.

Tool: Joern `v4.0.705`, release asset `joern-cli-macos-arm64.zip` (1,768,516,212 bytes). Its SHA-512 matched the published `.sha512` file (`d1f4ac18…881c10c`). JDK 21.0.13.1 (`prototypes/storage-bench/.tools/jdk/jdk-21.0.13.1+2`; vendor not checked). Joern heap set with `-J-Xmx16g` (8 g for the server). Machine: Apple Silicon arm64, 10 cores, 32 GB. One run per measurement, so timings are single samples.

### 3.2 Labelled reference [V: `prototypes/joern-flows/labelled-flows.tsv`]

I read the code and listed the personal-data flows that a GDPR reviewer would care about: card data, email, user id, IP address, password, address, chat text and user name, reaching a log, telemetry, DB write, outbound call, queue or mail. Within those files I took every such flow I found. For juice-shop I first picked the routes that write personal data (login, profile, password, order, memory, chat, login IP). 29 flows in total, each with file:line ranges for both ends:

- juice-shop J1 to J10. J10 is deliberately included: Address and Card records are persisted by finale-rest's generated REST handlers (`server.ts:478`, `:538`), with no application code path.
- payment P1 to P5. P3 flows through a thrown `Error` (`charge.js:85` to `index.js:26`).
- checkout C1 to C10, including flows through `json.Marshal` to HTTP POST (C6 to C8), through gRPC client stubs (C5, C9) and through `proto.Marshal` to a Kafka message (C10).
- accounting A1 (Kafka message to structured log) and A2 (shipping address to EF Core `dbContext.Add`).
- email E1 and E2 (request body to `Pony.mail` recipient and body).

Bias, an assumption [A]: one person labelled the flows, and only from code they had read, so the list leans toward flows that are visible in the code. Recall on this list is an upper bound for real-world recall.

### 3.3 Queries

- **Source sets** (`flows.sc`), per language, deliberately simple:
  - `request`: framework input. JS: `req`/`request`/`call` parameters and their `body|query|headers|params|cookies` fields, `authenticatedUsers.from|get`, baggage `getEntry`. Go: parameters typed `*…Request`. C#: `Consume`/`ParseFrom` and `message` parameters. Ruby: `request.body.read`, `JSON.parse`, `params`.
  - `name`: identifiers and fields whose names look like personal data (`email`, `address`, `card`, `password`, `user_id`, and so on), privado-style.
  - `all`: the union of the two.
- **Sink categories**: call arguments, excluding the receiver.
  - log: `logger.*`, `console.*`, slog, `Log.*`.
  - db: Sequelize/MarsDB verbs `query|create|update|insert|…`, and EF `Add|Update|ExecuteSql*`.
  - outbound: `fetch`, `streamText`, `NewRequest*`, `Do`, `*ServiceClient*`, `mail`.
  - telemetry: `setAttribute(s)`, `SetAttributes`.
  - queue: `ByteEncoder`, `SendMessage`.
- **Bulk mode** (`query.sh`): `sinks.reachableByFlows(sources)` per category. Scored by `match.py`. A label counts as found if a reported path contains an element in the source range whose code matches the label's `source_code`, and its last element is in the sink range and matches `sink_code`.
- **Targeted mode** (`verify.sh`): one query per label, from the nodes at the labelled source to the call arguments at the labelled sink. I inspected every returned shortest path by hand (`show_paths.py`) and rejected paths that did not carry the labelled data. Three labels were tightened after that inspection (P5, J9, C10 had matched on an unrelated argument or an intermediate assignment).
- **False positives**: random samples (seed 45) of distinct source-to-sink pairs that matched no label, each classified by hand as true flow, false (spurious path), false (not personal data) or ambiguous.
- **Cost**: `/usr/bin/time -l` wall time and maximum resident set size on the launcher, which waits on the JVM. `TIMING` lines from inside the script give CPG load and query time.

## 4. Implementation details that matter for integration [V unless marked]

- **CPG build**: `joern-parse <dir> --language <l> --output x.bin`. The frontend runs in a separate JVM, then default overlays and the `dataflowOss` layer are applied and saved, so a saved `cpg.bin` is query-ready.
  - jssrc warned `frontend/src/assets/private/three.js::program has more than 4000 definitions … Skipping` (`ReachingDefPass`). Large functions silently lose dataflow.
- **Workspace side effect**: `importCpg(path)` creates `./workspace/<name>.bin/` (a working copy of the CPG) in the current directory. The first run wrote 1.7 MB into the repo worktree before I moved all runs to the output directory.
- **macOS launcher**: every launcher calls `greadlink` (GNU coreutils) on Darwin and fails without it. A one-line shim to `/usr/bin/readlink` fixed it.
- **Helper binaries in the zip**: `astgen-macos-arm` (JS), `goastgen-macos-arm64`, `dotnetastgen-macos`, `rust_ast_gen-macos-arm`, `SwiftAstGen-mac`. This settles one open item of the earlier CPG research: they ship in the release zip. Their licences were not checked.
- **One path per source-sink pair**: `reachableByFlows` returns one representative path for each (source, sink) pair. In bulk mode on checkout, the path reported for `req` to the email POST went through `ctx`, not through `req.Email`. The real flow was not shown, even though the pair was reported. Targeted queries avoid this because the source is the labelled node.
- **Unmodelled external calls propagate taint between all their arguments, receiver included.** Example: `charge.js:97 enduserId` → `span` → `charge.js:106 span.recordException(err)` → `err` → `charge.js:107 setStatus({message: err.message})`. This settles the earlier open question "dropped or propagated" for JS: propagated. Go shows the same through `slog.String(…)` → `logger` → `ctx`.
- **Positions**: each path element has `filename` (relative to the directory given to `joern-parse`), `lineNumber` and `columnNumber`. JS nodes have `offset`/`offsetEnd` = `None` (seen on the J2 source node over the server). No end line or column is available for expressions; only `METHOD` has `lineNumberEnd`.

| Frontend | Line base | Column base | Evidence |
|---|---|---|---|
| jssrc (JS and TS) | 1 | 0 | `charge.js:52` `cvv` at CPG col 21, `awk index` 22; `saveLoginIp.ts:18` col 24 vs 25 |
| golang | 1 | 1 | `main.go:196` `req.UserId` col 31 vs 31 |
| csharpsrc | **0** | 0 | `Consume` at CPG line 63, file line 64; `consumeResult.Message` col 35 vs 36 |
| rubysrc | 1 | not checked | `data.email` at 93 = file line 93 |

## 5. Findings

### 5.1 Recall on the labelled flows

Targeted mode, call depth 4 [V: `verify-*-d4.log`, paths checked by hand]:

| Repo / service | Language | Found | Same-expression (AST alone would do) | Real dataflow paths | Missed and why |
|---|---|---|---|---|---|
| juice-shop | TS | 9/10 (9/9 code-visible) | J1, J3, J6 | J2 (header → `sanitizeSecure` → update), J4, J5, J7, J8, J9 (user name → `buildSystemPrompt` in the same file → LLM system prompt) | J10: finale-rest generated handlers, no code path [V] |
| payment | JS | 4/5 | none | P1, P2, P4, P5 (`call.request` across files `index.js` → `charge.js` → `lastFourDigits` → `logger.info`) | P3: thrown `Error` caught by the caller; exceptions are not tracked [V: no flow; mechanism A] |
| checkout | Go | 7/10 | C1 to C4 | C5, C9 (gRPC stubs via a parameter), C10 (address → `OrderResult` → `proto.Marshal` → Kafka message) | C6, C7, C8: the `map[string]interface{}{…}` literal passed to `json.Marshal` is missing from the CPG (that call has 0 arguments) [V: `debug-go.sc`] |
| accounting | C# | 1/2 | none | A1 (Kafka message → `ParseFrom` → `Log.OrderReceivedMessage`) | A2: object-initializer members (`new ShippingEntity { StreetAddress = … }`, file lines 116-127) have no CPG nodes [V: only the `new` call exists at CPG line 115] |
| email | Ruby | 0/2 | none | none | E1, E2: the flow from parameter `data` into the `tracer.in_span do … end` block is lost. `data@61` reaches `send_email(data)@70`, and `data.email@93` reaches `Pony.mail` (same expression), but parameter `data@78` reaches no `Pony.mail` argument [V: `debug-rb.sc`; closure capture as cause is A] |
| **otel-demo total** | 4 languages | **12/19** | 4 | 8 | |

- Call depth: at depth 1, C10 is lost. Everything else is unchanged. Depth 8 gave the same results as depth 4. [V: `verify-*-d1/d8`]
- Bulk mode with the same strict matcher, depth 4. The `all` source set gives juice-shop 7/10, payment 3/5, checkout 7/10, accounting 1/2 (read by hand because of the 0-based lines) and email 0/2. The `request` set gives juice-shop 5/10, payment 3/5 and checkout 4/10. Bulk recall is lower because of the representative-path effect (section 4), and because the harness truncates long sink code (P1). [V: `match.py` output]

### 5.2 False positives in bulk output

Volume at depth 4, as distinct (source line, sink line, category) pairs [V]: juice-shop 420 (`request`) and 1,829 (`all`); checkout 364 and 1,056; payment 32 and 78.

| Sample (pairs not matching a label) | True flow | Ambiguous | False | Dominant false-positive cause |
|---|---|---|---|---|
| juice-shop, `request`, no cap, 15 pairs | 3 | 2 | 10 | 7 spurious call links from backend routes or challenge snippets into unrelated Angular components (paths of 26 to 81 steps); 3 non-personal data (review id, search term) |
| juice-shop, `all`, paths of 20 steps or fewer, 10 pairs | 2 | 0 | 8 | spurious links into the frontend, the name heuristic (`BeeFaucetAddress`, route wiring `address.delAddressById`), error-callback propagation |
| checkout, `request`, no cap, 12 pairs | 0 | 0 | 12 | taint spreads through `ctx`, `logger` and `slog.*` arguments into unrelated log calls; sources in `order_log_test.go` and `genproto` |
| checkout, `all`, paths of 20 steps or fewer, 10 pairs | 5 (log-call level; often the wrong argument of the right call) | 0 | 5 | the same `ctx`/logger spread |
| payment, `all`, no cap, 8 pairs | 1 | 0 | 7 | `span` receiver spread to later `setStatus`/`setAttribute`; name heuristic (server bind `address`); card type |

The true unlabelled flows found this way include `checkout main.go:287` (user id in an error log) and the juice-shop seed data `data/datacreator.ts:273` (card holder name → `CardModel.create`). [V]

A 20-step path cap cut distinct pairs about 3 times on juice-shop (1,829 to 633) and about 5 times on checkout (1,056 to 220), with no loss of bulk recall in either. A 12-step cap lost labelled flows. [V] The sample is small (55 pairs, one judge), so these are rough rates [A].

### 5.3 Cost [V: `out/build-summary.txt`, `out/query-summary.txt`, verify logs]

| Target | Build s | Build peak RSS MB | `cpg.bin` MB | CPG load ms | Bulk query, depth 4, `request` / `all` (wall s incl. JVM; peak RSS MB) | Targeted, per query, depth 4 |
|---|---|---|---|---|---|---|
| juice-shop (TS) | 11.9 | 2,107 | 16.5 (479,018 nodes, 9,577 methods) | 140-180 | 4.6 s, 1,433 / 6.6 s, 3,779 (query 1.7 / 3.8 s) | 39-263 ms; whole run 3.8 s, 1,157 MB |
| payment (JS) | 2.0 | 314 | 0.2 | 50-70 | 2.8 s, 458 / 2.8 s, 458 | 5-50 ms |
| checkout (Go) | 9.7 | 544 | 0.6 | about 50 | 3.2 s, 594 / 3.5 s, 686 (query 0.5 / 0.8 s) | 9-57 ms |
| accounting (C#) | 4.9 | 777 | 0.2 | about 50 | 2.9 s, 469 / 2.7 s, 464 | 8-39 ms |
| email (Ruby) | 3.4 | 465 | 0.2 | about 45 | 2.9 s, 470 / 2.8 s, 478 | 9-31 ms |

Call depth on juice-shop:
- Bulk `all`: depth 8 took 35.3 s wall and 11,220 MB peak RSS (query 32.1 s), against 6.6 s and 3,779 MB at depth 4, for 2,962 vs 2,865 flows and the same 7/10 recall.
- Targeted: depth 8 took 10.1 s and 6,224 MB, against 3.8 s and 1,157 MB at depth 4. Single queries grew from 206 ms to 3.5 s (J2) and from 134 ms to 2.9 s (J4).

About 2.5 s of every script run is JVM start and script compilation (payment total 2.8 s with a 0.1 s query). [V]

### 5.4 On-demand query path [V: `prototypes/joern-flows/server_query.sh`, `out/server-run.txt`]

- I started `joern --server --server-host 127.0.0.1 --server-port 18089 --server-auth-username … --server-auth-password …`, with `-J-Xmx8g`. It was ready in about 1 s.
- `POST /query-sync {"query": "importCpg(\"…/juice-shop.bin\")"}` took 0.07 to 0.26 s.
- The J2 hypothesis query, run three times, took 0.12, 0.07 and 0.07 s per HTTP round trip. It returned the path `routes/saveLoginIp.ts:18 … :25 … :32`.
- Contract problems found:
  1. A compile error still returns `"success": true`. The error is in `stdout`.
  2. `stdout` is the REPL echo with ANSI colour codes, and it prints every intermediate `val` as well as the result.
  3. The console already defines an implicit `EngineContext`, so a second implicit fails with "Ambiguous given instances". Depth must be passed explicitly (`reachableByFlows(src)(using ctx)`).
  4. The server runs arbitrary Scala, so it is not a sandbox (consistent with prior research).

### 5.5 Location mapping

Paths map cleanly to a file relative to the CPG root. For otel-demo, the CPG root was the service directory, so `main.go` must be prefixed with `src/checkout/`. A start line exists on every path element I saw. Columns and C# lines need the per-frontend base correction in section 4. Ranges need an end position that Joern does not give for expressions. The adapter can take it from the AST node's own text or from tree-sitter at that position. [V for the gap; P for the fix] Joern node ids are not stable across builds (`graphify-and-flatgraph-reuse.md`), so a claim must hold the normalised path, line and column, never a node id. [V, prior]

## 6. Reusable parts

- Joern CLI and server as they are. No fork or patch was needed (only a `greadlink` shim on macOS). [V]
- The prototype's query templates (`verify.sc` for targeted, `flows.sc` for bulk) are a starting point for AppIntel-owned, parameterised query templates. [P]
- The labelled flows with file:line (`labelled-flows.tsv`) can seed the PoC evaluation set for #17. [P]
  - **Withdrawn (2026-12-10, decision 0014):** the OTel labels are quarantined, and the evaluation set must not be seeded from them. juice-shop stays a development subject. See the Correction section at the top.

## 7. Licence

Joern is Apache-2.0 (prior research, `code-property-graph-engines.md` section 9). Shipping it as a separate process beside a Rust binary raises no copyleft issue [A: not legal advice]. The native helper binaries bundled in the zip (astgen, goastgen, dotnetastgen, rust_ast_gen, SwiftAstGen) were not licence-checked. The JDK's vendor and licence were not checked; OpenJDK builds are usually GPLv2 with the Classpath Exception [A].

## 8. Limits and risks

- **Over-propagation** through unmodelled calls (receiver to argument, `ctx`, loggers) makes bulk output unusable as claims without AppIntel-maintained semantics, such as "`slog.String(k, v)` passes v to its return only" and "`ctx` does not carry data". This semantics pack is ongoing maintenance per framework. [V for the behaviour; A for the size of the work]
- **Spurious call resolution in JS/TS**: one CPG holding backend, frontend and challenge snippets links unrelated methods. One CPG per deployable, with tests, fixtures, generated code and snippets excluded, is needed. [V for the effect; P for the remedy]
- **Frontend gaps that lose real flows**: Go map literals, C# object initializers, Ruby block closures, JS exceptions, framework-generated handlers. Each needs an upstream fix, a pre-pass, or another detector. [V]
- **Silent loss**: the `ReachingDefPass` skip on functions with more than 4,000 definitions is only a WARN line. C# calls with no enclosing method (4 of 297, `nameof(…)` in attributes) crash naive scripts with an NPE. [V]
- **Version churn**: Joern releases daily, so the pinned version must be re-validated against this label set on each upgrade. [V, prior]
- **Small, easy repositories**: on Sentry or cal.com scale, cost will be higher. The depth-8 jump (11 GB on 108k lines) is a warning. [A]

## 9. Evidence

- Prototype and labels: `prototypes/joern-flows/`, with `labelled-flows.tsv`, `flows.sc`, `verify.sc`, `match.py`, `show_paths.py` and `server_query.sh`.
- Raw outputs, not committed, in the session scratchpad: `/private/tmp/claude-501/-Users-danielrispler-work-appintel/49a4c2c5-24ed-4093-85d5-4f44dd4cf0f8/scratchpad/out/`. They include `build-*.log`, `query-*.log`, `flows-*.jsonl`, `verify-*.log/jsonl` (depths 1, 4 and 8), `server-run.txt`, and the debug scripts `../debug-go.sc`, `../debug-cs.sc` and `../debug-rb.sc`. A reboot may clear them. Rerun from the README to reproduce. **Update (2026-12-10):** the verify outputs (`verify-*.log/jsonl`, depths 1, 4 and 8), the build logs and the build, query and server summaries are now committed in `prototypes/joern-flows/results/`, because the corrections above cite them. The bulk `flows-*.jsonl` sweeps (about 70 MB) are not committed.
- Joern release: https://github.com/joernio/joern/releases/tag/v4.0.705 (asset and `.sha512`).
- Prior research: `../open-source/code-property-graph-engines.md`, `../open-source/graphify-and-flatgraph-reuse.md`, `../../decisions/0001-storage-postgresql-with-in-memory-graph-projection.md`.

## 10. Recommendation [P]

1. **Joern is the PoC dataflow engine for JS/TS, in targeted mode.** A rule, an AI hypothesis or a route/field extractor proposes "value at A may reach sink B". Joern confirms it with a path, or does not. A confirmed path is recorded as observed, tool-derived evidence. A miss means "not confirmed", never "no flow".
   - **Correction (2026-12-10, decision 0014):** with no negative pairs, the false-confirmation rate is unknown. Pass-through semantics also confirm hashed or sanitised values as raw flows. A confirmation alone does not make a flow verified (decision 0014, item 4). E1 (#75) measures this.
2. **Go: include it, with the map-literal gap listed as a known limitation** and a regression label (C6) so an upstream fix is noticed. **C# and Ruby: no dataflow claims in the PoC.** At most, use them for structural facts until their frontend gaps are fixed. Java, Python, Kotlin and Rust remain unmeasured.
3. **Do not turn bulk sweeps into claims.** If they are used at all, rank them by path length (20 steps or fewer) as leads for review or for the AI layer, labelled as unverified.
4. **How a Rust core drives it.** The adapter keeps an engine-independent claim shape, consistent with ADR 0001 (code graphs stay in their engines, queried on demand):
   - Spawn `joern-parse` once per (deployable, language) root and keep `cpg.bin` beside the analysis.
   - For interactive or iterative work, run one `joern --server` bound to 127.0.0.1 with generated credentials. Load each CPG once. Send only AppIntel-owned query templates with validated parameters (paths, line numbers, regexes built by the adapter, never text taken from the analysed repository).
   - Have each template print one JSON line between fixed markers. The adapter parses that, not the `success` flag.
   - For batch runs, use `joern --script` with `--param` and a JSON output file. That costs about 2.5 s of JVM start per run, but the contract is more stable.
5. **Claim mapping.** A flow claim holds:
   - the source and sink as repo-relative path, start line and column, normalised by a per-frontend base table, with the end position taken from the AST text;
   - the sink category and the full path;
   - the engine and version (`joern v4.0.705`), query template id and parameters, call depth, and a hash of the `cpg.bin` and source commit;
   - the status "tool-derived, unverified".

   It holds no Joern node ids.
6. **Defaults**: call depth 4 (depth 1 lost a real flow; depth 8 added nothing and cost 5 to 9 times more). At juice-shop scale, depth 4 peaked at 3.8 GB RSS for the bulk sweep and 1.2 GB for targeted queries, so a 4 to 6 GB heap is a reasonable starting budget [A: not tested with a lower `-Xmx`]. Budget more for large repositories.

This agrees with `code-property-graph-engines.md` (upstream Joern, external process, JS/TS first, Go with more testing). It adds measured C# and Ruby limits, which that document did not cover. Nothing here contradicts ADR 0001.

## 11. Remaining uncertainty

- Java, Python, Kotlin and Rust were not run. The earlier tiering (Java and Python first) is still unmeasured.
- The label set is small (29 flows), and one person labelled them from code they had read. The false-positive samples are small (55 pairs, one judge). Treat all rates as rough.
- Cost on large repositories (cal.com, Sentry) is unknown. Timings are single runs on one Apple Silicon machine. Linux was not tried.
- Custom semantics (`FullNameSemantics`) were not tried, so how much they cut false positives is not measured.
- Whether the Go map-literal, C# object-initializer and Ruby block gaps are known upstream issues, or fixed after v4.0.705, was not checked.
- Licences of the bundled native helper binaries were not checked.
- `/usr/bin/time -l` peak RSS on the launcher is assumed to cover the JVM child processes it waited on. The frontend's separate process during `joern-parse` may not be fully captured. [A]
- `joern-slice` output, which might give a stabler machine-readable contract than the REPL, was not examined.
