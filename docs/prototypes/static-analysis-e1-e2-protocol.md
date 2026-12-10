# Static-analysis experiments E1 and E2: pre-registered protocol

Status: draft (not yet reviewed, nothing run). Date: 2026-12-10. Tickets: corpus and ground truth [#74](https://github.com/danielrispler/appintel/issues/74), E1 [#75](https://github.com/danielrispler/appintel/issues/75), E2 [#76](https://github.com/danielrispler/appintel/issues/76). Feeds the decision ticket [#80](https://github.com/danielrispler/appintel/issues/80). Mandated by decision 0014 (`../decisions/0014-audit-remediation-narrower-poc-and-reopened-decisions.md`, rules 4 and 7). The weaknesses it answers are set out in `../reviews/2026-12-10-audit-assessment.md` §2 (Joern) and §3 (structural extraction).

Marks: **[V]** verified (command, file or source named), **[VC]** vendor claim, **[A]** assumption, **[P]** proposal. This document fixes the method before any tool runs. A change after review is recorded in section 15 with its date and reason. A change made after any held-out result has been seen is reported as post hoc and never feeds the decision.

## 1. Decisions fed and questions

| Decision | What could change |
|---|---|
| 0003 | Rule 2 (Joern as the only flow confirmer), rule 3 (how type-dependent facts are met without our own type resolver), rule 4 (Opengrep "not in the PoC") |
| 0010 | The substrate under the TS/JS extractors, and the support level declared per capability |
| 0006 | The method table in `../knowledge/verification.md` §1: one row per method actually adopted (section 9 here) |
| 0009 | Nothing to decide here: decision 0014 already makes the corpus the development set, with juice-shop kept for Express only |

Decision 0014 has already narrowed the PoC and reopened decisions 0003 and 0010 for the TypeScript substrate and the dataflow engine. The narrowed scope:
- TS/JS only;
- Next.js App Router with server actions, Express, Prisma, Drizzle;
- macOS only;
- Go deferred.

Pages Router is out of scope.

- **Q1 (E1).** Which engine or combination confirms a candidate personal-data flow in this stack, at what recall and false-confirmation rate, cross-file and cross-component?
- **Q2 (E1).** Do the engines add measurable value over an intraprocedural def-use control?
- **Q3 (E2).** Which smallest combination of tree-sitter, Oxc and a TypeScript type checker extracts each gated fact class at P ≥ 0.90 and R ≥ 0.80 on held-out code?
- **Q4 (E2).** What share of gated facts needs types, and does a checker run without `node_modules` close them?
- **Q5.** Is the proposed symbol identity (path, qualified name, kind, receiver) unique on real code?
- **Q6.** What does each method establish, and where does it silently lose coverage?

## 2. Hypotheses

Each is falsified by the stated result on the held-out repositories (section 3).

| Id | Hypothesis | Falsified if |
|---|---|---|
| H1 | Joern with default semantics over-confirms: false-confirmation rate (FCR) > 20% | FCR ≤ 10% |
| H2 | A minimal semantics pack (ORM builders, SDK clients, loggers, hash and pseudonymisation calls) brings Joern's FCR to ≤ 10% and costs ≤ 10 points of strict recall | FCR > 10%, or recall falls by more than 10 points |
| H3 | Joern's strict recall on cross-file positives in Next.js, TSX and alias-heavy code is ≥ 0.60 | below 0.60 |
| H4 | Opengrep interfile reaches cross-file strict recall within 10 points of Joern with the pack, at FCR ≤ 10% | gap > 10 points, or FCR > 10% |
| H5 | On intra-function positives the def-use control reaches ≥ 80% of the best engine's recall, so engine value lies mainly in cross-function flows | below 80% |
| H6 | Anchoring templates on the candidate locator removes anchor drift (section 7): ≤ 5% of positive confirmations start elsewhere | > 5% |
| H7 | Oxc alone (parser, semantic, resolver) meets P ≥ 0.90 and R ≥ 0.80 for routes, server actions, ORM sites, environment keys and import resolution | any of those classes fails |
| H8 | More than 10% of outbound-call and call-edge facts need types (factories, dependency injection), and a checker without `node_modules` recovers ≥ 80% of them | ≤ 10% need types, or recovery < 80% |
| H9 | tree-sitter plus oxc_resolver is never more than 3 points better than Oxc on any class, so tree-sitter adds nothing beside Oxc | > 3 points better on some class |
| H10 | The symbol identity is unique for ≥ 99.5% of definitions | below 99.5% |
| H11 | ≥ 80% of cross-component pairs can be stitched by matching (HTTP method, normalised path template) between E2 route facts and client-call facts | below 80% |

## 3. Corpus

All five are public, permissively licensed, not forks [V: `gh api repos/<repo>`, field `fork` false], not official framework examples, and not derived from saas-starter (no `validatedActionWithUser`, `getTeamForUser` or `ActivityType.SIGN_UP` in any of them) [V: grep over the pinned tarballs]. Each was checked only for the features below. Lines are all `.ts/.tsx/.js/.jsx` lines at the commit, tests included [V: counted from the tarball].

| Repo | Commit | Licence | Lines | Why | Role |
|---|---|---|---|---|---|
| [codu-code/codu](https://github.com/codu-code/codu) | `4c0de11926963d4125bfb51926d9fa23dd61ae4e` | Apache-2.0 | 61k | A production community site: App Router, Drizzle, 20 tRPC routers, a next-safe-action client (`authActionClient`), 18 barrel `index.ts`, `@/` alias, nodemailer, AWS SDK (Bedrock LLM, DynamoDB, SSM), PostHog, CDK lambdas as separate components | tuning |
| [digitalocean/sea-notes-saas-starter-kit](https://github.com/digitalocean/sea-notes-saas-starter-kit) | `c9385c6c71fdb69303a5629d88213cbddd3b723b` | MIT | 23k | Prisma behind a database factory (service indirection), route handlers wrapped by hand-written HOFs (`withAuth`, `withStripeAuth`), `baseUrl` imports (`lib/...`), Stripe behind a billing factory, Resend, OpenAI, password hashing | tuning |
| [sadmann7/skateshop](https://github.com/sadmann7/skateshop) | `721baa66f6fc2a8f4e2d44641828b6ea504f3c8b` | MIT | 117k | A pnpm/turbo monorepo: Next.js app plus workspace packages (`@skateshop/db` Drizzle, `@skateshop/env`), 24 `"use server"` files, 19 route-handler files (Stripe and Clerk webhooks), Stripe Connect, Resend, uploadthing, `@/` alias, customers, addresses and orders | **held-out** |
| [body-emad1223/ecommerce-platform](https://github.com/body-emad1223/ecommerce-platform) | `e0611a5d924e410f0bba40422eeb4a4e22c89d29` | MIT | 44k | **Multi-component:** a Next.js App Router storefront calling an Express API over HTTP (axios, `/api/v1`). The API has 24 routers mounted by `app.use(prefix, router)`, 90 `asyncHandler(...)` wrappers, tsyringe dependency injection, Prisma (234 query sites), BullMQ, Stripe, nodemailer, bcrypt, winston, passport | **held-out** |
| [moinulmoin/chadnext](https://github.com/moinulmoin/chadnext) | `1a1f25a6de88453bd3c80efa8c3f61f9c159661c` | MIT | 10k | Prisma, server actions wrapped by next-safe-action (`authActionClient`), a `~/` alias instead of `@/`, Stripe, Resend, uploadthing | **held-out** |
| juice-shop (decision 0009) | as pinned in `../research/technical/joern-on-representative-repositories.md` | MIT | | Express only, existing development repository; its 10 earlier flow labels may be used for tuning only | tuning (secondary) |

- **Held-out means:** extraction rules, template generators, semantics packs and the scorer are frozen (git tag `sa-arms-freeze`) before any arm runs on a held-out repository. After the experiment all five repositories join the development set and may be tuned on freely [P].
- **Labelling scope** is the production source of each repository: tests, end-to-end suites, seeds, migrations, generated code and the `packages/ui` component library are excluded. The exact include list per repository is written to `corpus.lock` before labelling.
- **Gaps** [V for absence in these five]:
  - **No Pages Router code.** None is needed: decision 0014 scopes Next.js to the App Router.
  - **No hand-written HOF around a server action** (the saas-starter idiom). This is a recorded coverage gap. Unwrapping hand-written wrappers is measured on route-handler HOFs (`withAuth`, `withStripeAuth`) and on Express `asyncHandler`. The server-action HOF case stays provisional until M0.
  - **No LLM SDK in the held-out repositories.** Bedrock and OpenAI appear only in the tuning ones.
- **Exclusion list for the evaluation dataset (M0):** the five repositories above, at any commit, and their forks, plus juice-shop. Neither the held-out framework patterns nor any evaluation subject may come from them. M0 copies this list into the dataset's README [P].

## 4. Ground truth

**Separation.** Ground truth is written before any arm runs and is kept outside the public repository until scoring, in a local directory outside every worktree. At freeze, a SHA-256 manifest of every ground-truth file is committed as `prototypes/static-analysis/ground-truth.manifest` (tag `sa-gt-freeze`). The files themselves are committed after scoring, so the freeze can be checked. Arm builders run in separate sessions and worktrees that never receive the path. They get only the tuning repositories' ground truth, and for held-out repositories the unlabelled candidate list (below). The owner judged process separation enough and ruled out encryption (2026-12-10).

**Leakage rule.** The adjudicating session never builds or tunes an arm. No arm-building session reads held-out ground truth before scoring. The engines under test are deterministic, so the risk to guard is information leakage, not model-family bias.

**Labellers.** Two non-Claude families through their official CLIs on subscriptions: Codex (OpenAI) and Antigravity `agy` with a pinned Gemini model (the model id is recorded, because Antigravity also serves Claude). Each works from the source alone, with the same written instructions, and sees no tool output. The **adjudicator** is a third agent: a separate Claude Code session that reads the code, records its reasoning, and never sees arm code or results. The owner accepted this on 2026-12-10, subject to the leakage rule above.

**Procedure.**
1. *E2 facts.* Each labeller enumerates, independently, every fact of the classes in section 6 within the labelling scope. Call edges and import resolution are enumerated in a fixed sample instead: 15 files per repository, drawn with a recorded seed from the scope before labelling.
2. *E1 flows.* Each labeller proposes positives and negatives against quotas (below). Every proposed flow then goes to the *other* family **blind**: it gets the source and sink locators and the question, and answers flow, no flow or transformed, with the intermediate functions. Agreement on polarity and hops accepts the item. Otherwise it goes to adjudication. The final set is drawn per stratum by a seeded random pick from the accepted pool, so no one chooses flows for or against an engine.
3. *Validation*, deterministic and run on every item: the path exists at the commit; the line range is valid; the snippet hash matches; the symbol text occurs in the range; source and sink differ; the route path template agrees with the file path for Next.js files.
4. *Adjudication* of every disagreement, every single-labeller item and a 20% sample of agreed items. If more than 10% of that sample is wrong, all agreed items of that class are adjudicated. Disagreements the adjudicator cannot settle from the code go to the owner, with the evidence.
5. *Omissions found while scoring.* An arm fact missing from the ground truth goes to the adjudicator without the arm's name. Metrics are reported before and after this adjudication, and the decision uses the "after" numbers.

**The E1 question, fixed.** Does the value denoted by the source expression reach the sink argument, changed only by value-preserving operations? Value-preserving means copy, field access, destructuring, spread, serialisation, and validation that returns its input (for example `schema.parse`). Hashing, pseudonymisation, encryption and truncation do not preserve the value.

**E1 quotas.** Held-out: ≥ 30 positives and ≥ 20 negatives. Tuning: ≥ 12 positives and ≥ 8 negatives.
- Positives: ≥ 40% cross-file, and each of the following at least twice:
  - a server action through a library wrapper to `db.insert` or `prisma.x.create`;
  - a route handler through a service to Stripe or a logger;
  - a form field in TSX to an action parameter;
  - an import through a tsconfig alias and a re-export;
  - an Express handler through dependency injection to Prisma.
- Cross-component: ≥ 4 pairs, each scored as two halves. Example: the storefront's axios call, and the Express handler that writes to the database.
- Negatives, each at least 3 times:
  - the same singleton receiver with different data, such as `db.insert(auditLog)` after `db.insert(users)`;
  - a hashed or pseudonymised value reaching the sink;
  - a field read but not forwarded;
  - a sibling field of an object literal;
  - a spread of a logger or context object.

**Label schema** (one JSON object per line):

```
common:   id, repo, commit, kind (flow | fact), labeller, provenance (agreed-validated | adjudicated | agreed-unreviewed), notes
locator:  { path, start_line, end_line, start_col?, end_col?, snippet_sha256, symbol }
flow:     polarity (positive | negative), negative_kind?, source { locator, expr, data_category },
          sink { locator, callee, arg (index or property path), sink_kind (db_write | outbound_http | sdk | log | email | analytics | llm | queue) },
          trigger_locator?, hops [locator], transformation (none | hashed | pseudonymised | encrypted | truncated),
          cross_file, cross_component, component_pair_id?, stitch_key? { method, path_template }
fact:     class (route_handler | server_action | orm_site | env_key | outbound_call | call_edge | import_resolution),
          locator, needs_types (yes | no, with one-line reason), plus per class:
          route_handler: framework (next_app | express), methods, path_template, handler_symbol
          server_action: exported_name, wrapper_chain [callee], directive (file | inline)
          orm_site: orm (prisma | drizzle), model_or_table, operation (create | read | update | delete | upsert | raw)
          env_key: key, access (process_env | wrapper_module)
          outbound_call: client (fetch | axios | sdk), sdk?, operation, target (static URL template | dynamic)
          call_edge: callee_def { path, qualified_name } | external { package, export }
          import_resolution: specifier, imported_name, target { path, export } | external { package }, reexport_chain [path]
```

`needs_types` is yes when the fact cannot be settled from syntax, scope binding and module resolution inside the repository. Example: the receiver of `stripe.customers.create` is the return value of a factory function.

## 5. E1 arms and procedure

**Input to every arm:** the candidate list, which holds source and sink locators with neutral ids, shuffled, and no polarity. Templates and rules are generated by an adapter from the locator (file, line, column, AST node), never written per label, and frozen before held-out runs. All arms run under a macOS `sandbox-exec` profile with no network and the corpus read-only (decision 0008).

| Arm | Configuration |
|---|---|
| J0 | Joern v4.0.705, one CPG per deployable, call depth 4, path limit 20, sink receiver excluded, **default semantics**. The source node is anchored on the locator's expression and the sink on the argument. Every path is reported, with the counts of matched source and sink nodes |
| J1 | J0 plus a minimal semantics pack. Hash and pseudonymisation calls do not pass argument to return. ORM builder, SDK client, logger and `ctx` receivers do not carry argument data to later calls. The pack is written on tuning code only and kept under 30 entries |
| O1 | Opengrep v2.1.0, `--enable-interfile`, rule option `taint_interfile: true`, `--interfile-depth` recorded. One generated rule per candidate. Opengrep rules match patterns, not locations, so a source cannot be anchored to a file and line [A: from the rule syntax; confirmed in the pre-run check], and findings are filtered afterwards to those whose source and sink spans contain the candidate locators. Finding counts are recorded before and after the filter |
| C0 (control) | An intraprocedural def-use pass on Oxc semantic (on tree-sitter if Oxc is not ready on day 1): the source binding reaches the sink argument through local assignments only. It measures the engines' marginal value and is not a product candidate |
| K-and, K-or | J1 and O1 both confirm; either confirms. Computed from the raw results, with no new runs |
| K-stitch | Oxc-resolved call edges join engine-confirmed segments: one segment ends at argument i of a resolved call, the next starts at parameter i of the callee. Nothing beyond concatenation, so decision 0003 rule 3 still holds |

**Procedure.**
1. Pre-run checks, at most half a day in total and recorded:
   - jssrc2cpg's default directory exclusions are overridden by an explicit include list, and what the defaults would have dropped is logged;
   - Opengrep's TSX parsing and tsconfig `paths` reading are tried on one tuning file [VC until then];
   - helper binary and JDK licences are listed.
2. Tune the adapters, the semantics pack and the rule generator on the tuning repositories only, then freeze.
3. Run every arm on held-out candidates in batches of 10 per script-mode invocation, after a cold start.
4. Score cross-component halves like other flows. The stitch is attempted from E2's route and client-call facts (H11).

## 6. E2 arms and procedure

**Gated fact classes:**
- route handlers: Next.js `app/**/route.ts`, and Express routers including `app.use(prefix, router)` prefixes;
- server actions, including those wrapped by a library or a HOF;
- ORM query sites with their model or table (Prisma, Drizzle);
- `process.env` keys, including reads through env wrapper modules;
- outbound calls: `fetch`, `axios`, and SDK clients including `new Stripe()`;
- cross-file call edges;
- import resolution through aliases, `baseUrl`, re-exports, renamed defaults, `.js` to `.ts` and workspace packages.

Every arm runs without `node_modules`, with no network, and never executes project code (decision 0008).

| Arm | Configuration |
|---|---|
| T | tree-sitter (TS, TSX) queries plus oxc_resolver for module resolution |
| X | Oxc: oxc_parser, oxc_semantic (scopes, symbols, references, module records including re-exports) and oxc_resolver (tsconfig `paths`, `extends`, `references`, `exports`) [VC for features until read at source]. Crate version pinned at the start (crates_v0.162.0 and oxc-resolver v11.25.0 are the latest releases on 2026-12-10 [V: GitHub releases]) |
| C6 | The TypeScript 6 compiler API (`Program` and checker) on Node, from `typescript@6` or `@typescript/typescript6`, with external and Prisma-generated types left as `any` |
| C7 | TypeScript 7.1 native through its new API (`typescript/sync`), **only if** a half-day spike shows checker queries working without `node_modules`. Otherwise it is dropped and the reason recorded |
| X+C6, X+C7, T+X | Combinations: the checker is queried only for facts the syntax arm marks unresolved |

On tsgo [V]: `microsoft/typescript-go` was archived on 2026-08-31 after TypeScript 7.0.2 (2026-07-08); work continues in `microsoft/TypeScript` (7.1 RC, 2026-12-04). TypeScript 7.0 "does not ship with an API", and 7.1 adds one that is not yet called stable [VC: TypeScript 7.0 and 7.1 RC announcements]. `tsc --noEmit` alone yields diagnostics, not facts. The 7.1 API is a JavaScript client of the native process, so C7 may still need a Node host [A]. The spike records whether the native binary can be driven without Node, because that settles the "Node runtime versus native binary" cost question in decision 0014.

**Procedure.**
1. Write the extraction rules for each arm on the tuning repositories. Rules key on framework APIs, such as `createSafeActionClient` and the bindings that flow from it, never on repository identifiers. A grep guard rejects any identifier that is defined in only one corpus repository (decision 0010 rule 3).
2. Freeze, then run on the held-out repositories.
3. Score per class.
4. For identity (Q5), compute (path, qualified name, kind, receiver) for every definition the best arm extracts in all five repositories, count collisions, and classify each one by hand.

## 7. Metrics

All metrics are reported per repository and pooled, separately for tuning and held-out, with 95% Wilson intervals. Small counts are given as k/n.

- **Strict confirmation** (E1): at least one reported path starts inside the source expression's span and ends at the labelled sink argument.
- **Loose confirmation:** any path or finding reported for the candidate.
- **Recall** = strict-confirmed positives / positives. It is reported overall, cross-file, intra-function, and per cross-component half.
- **False-confirmation rate (FCR)** = loosely confirmed negatives / negatives. Loose is deliberately conservative. It is also reported per negative kind.
- **Anchor drift** = positives confirmed loosely but not strictly, over loose confirmations.
- **Transformation handling** = hashed or pseudonymised negatives not confirmed, over those negatives. It is reported together with recall on positives that pass through value-preserving validation.
- **Stitch rate** (H11) = cross-component pairs whose two halves match on (method, normalised path template) from extracted facts, over all pairs. A false stitch is counted against it.
- **Path volume:** the number of paths and of matched source and sink nodes per candidate (median and maximum).
- **Cost:**
  - cold start: process start, CPG build or load, first query;
  - per-batch wall time for 10 candidates;
  - peak RSS, from `/usr/bin/time -l`;
  - on-disk artefact size;
  - binary and runtime size (JVM, Node, native).
- **Silent coverage loss**, which is a metric and not a footnote:
  - files in scope that are absent from the engine's input or output, including default directory excludes and parse failures;
  - functions skipped by `ReachingDefPass` (more than 4,000 definitions);
  - queries that hit the path limit or depth bound.
- **E2 precision and recall** per class:
  - A fact matches when the locators overlap and every key attribute is equal. Attributes are compared after normalisation: path templates canonicalised, model names case-folded.
  - Precision = matched / extracted; recall = matched / ground truth.
  - Call edges and import resolution are scored only within the sampled files.
- **Types:** the share of held-out gated facts with `needs_types = yes`, per class, and the recall of each arm on that subset.
- **Identity collision rate** = definitions that share an identity with another distinct definition, over all definitions.

## 8. Decision criteria

Set now and applied to held-out results only.

**E1.** An arm qualifies when all of the following hold:
- strict recall ≥ 0.70 overall and ≥ 0.60 cross-file;
- FCR ≤ 0.10 (at most 2 of 20);
- no hashed or pseudonymised negative is confirmed;
- cross-file recall is at least 0.30 above the control's;
- silent coverage loss on the scope is ≤ 5% of files, or every lost file is reported.

Then:
- **One arm qualifies:** it becomes the confirmer. J1 keeps decision 0003 and adds a semantics pack. O1 amends rule 4.
- **Both J1 and O1 qualify:** prefer the lower FCR, then lower operating cost (process count, runtime, memory), then higher recall.
- **Combinations:**
  - K-and is adopted only if it cuts FCR by ≥ 5 points while recall still qualifies;
  - K-or only if it adds ≥ 10 points of recall with FCR ≤ 0.10;
  - K-stitch only if it adds ≥ 10 points of cross-file recall over the best single arm.
- **Nothing qualifies:** dataflow confirmation for TS is declared *partial* or *unsupported*. Engine output may still be recorded as evidence with its coverage, but it cannot lift a flow claim above what decision 0006 allows for an unqualified method. No own engine is built (decision 0003 rule 3). The owner decides in #80.
- **Below quota** (held-out positives < 30 or negatives < 20 after adjudication): E1 is reported as inconclusive for the affected strata.

**E2.**
- Per class, adopt the smallest combination that reaches P ≥ 0.90 and R ≥ 0.80. "Smallest" is ordered X < T < T+X < X+C7 < X+C6: fewest components first, Rust-only before a Node runtime.
- A type checker is added only if more than 10% of the gated facts need types **and** the checker raises recall on that subset to ≥ 0.80 without pushing another class below threshold.
- A class no combination meets gets the support level *partial*, with its gaps named.
- If three or more of the seven classes are partial under every arm, the structural route itself goes back to #80.
- A class with fewer than 20 held-out facts is reported as "insufficient", and its support level stays provisional until M0.
- **Mixed results across classes are expected:** different classes may come from different arms, provided the union stays the smallest qualifying set. Cost is weighed after accuracy: Node dependency versus native binary, licence, binary size, startup.

**Identity.** If H10 fails, #80 must amend the identity before the knowledge model is implemented.

## 9. What each method establishes

This is filled from the results and feeds the method table of decision 0006. The hypotheses below are entered now. A measured cell replaces its hypothesis and keeps the source file named.

| Method | Establishes (hypothesis) | Does not establish | Known limits to measure | Measured (fill in) |
|---|---|---|---|---|
| Joern template, default semantics | A path exists under Joern's analysis model within the recorded depth, path limit and files | That the labelled value, rather than a value derived from it, reaches the sink; feasibility; absence of other paths | pass-through of unmodelled calls; >4,000-definition skip; default excludes; no end position | FCR, recall, drift, loss |
| Joern template plus semantics pack | As above, under AppIntel-maintained semantics | That the pack is complete for libraries outside it | pack staleness per library version | |
| Opengrep interfile rule | A taint finding links code matching the source pattern to code matching the sink pattern, interfile up to the recorded depth | That the finding is anchored at the candidate (post-filter only) | pattern-based anchoring; interfile maturity (since v2.0.0, 2026-11-13) | |
| Intraprocedural def-use (control) | A local binding reaches a call argument inside one function | Anything across functions | | |
| tree-sitter query | A syntactic pattern matched at a location | That a name refers to a given definition | no binding | |
| Oxc semantic | A reference binds to a declaration in the same file; a module record exports a name | Types, or any dynamic dispatch | | |
| oxc_resolver | A specifier resolves to a file under the repository's tsconfig and package metadata, without `node_modules` | Resolution of external packages | `extends` that points into `node_modules` | |
| TypeScript checker without `node_modules` | The inferred type of an expression, with external types as `any` | Types that come from external or generated code | Prisma client types absent | |
| Cross-component stitch | Client-call and route facts share a method and a path template | That the deployed client calls that deployment | base-URL configuration | |

## 10. Independent review checkpoints

**The reviewer is Codex**, a different model family, at R0, R2 and R3. If Codex is unavailable, a fresh Claude agent that wrote none of the protocol, harness, scorer or arms reviews instead. The record names which one reviewed.

1. **R0, the protocol**, before any labelling. Codex checks hypotheses, quotas, metrics and criteria against this brief and decisions 0003, 0006, 0008, 0009 and 0010. Findings are resolved in section 15.
2. **R1, the ground-truth freeze**, before held-out runs:
   - the validator report shows zero failures;
   - the adjudication log is complete;
   - the manifest and the `sa-gt-freeze` tag exist.
3. **R2, harness and scorer**, before scoring. Codex reviews the harness and scorer code. It reads the scorer against section 7 and runs it on a hand-made fixture with known answers (≥ 10 cases, including drift, a false stitch and an omission). The tag `sa-arms-freeze` is checked to predate every held-out run, from git history and run logs.
4. **R3, raw results**, before the results document is accepted. Codex verifies them:
   - every headline number is recomputed from `raw/`;
   - every false confirmation, and 5 random strict confirmations per arm, is checked against the code;
   - each conclusion in the results document cites its raw file.

## 11. Stopping conditions and time-box

- **Shared labelling:** at most 2 working days. Then E1 (at most 3 working days) and E2 (at most 2) run in parallel, in separate sessions.
- **Stop an arm** when it:
  - needs network access, needs to execute project code, or carries an incompatible licence;
  - misses its pre-run check;
  - exceeds half a day of setup beyond its plan.
- **Stop an experiment** when its decision rule (section 8) can be applied to every arm still running. No further tuning follows a held-out result. A fix made after one is reported as post hoc.
- **At the time-box:** whatever has not been run is reported as not run, and the affected questions as inconclusive.
- This is a measurement, not a research phase. Questions that come up go to section 15 or to #80 and are not chased.

## 12. Threats to validity

- **Labellers** share blind spots, and agreement is not correctness. Provenance is reported per item. Their negatives may be easier than real ones.
- **Candidates come from the ground truth.** Real discovery is noisier, so E1 measures confirmation, not discovery.
- **Held-out size:** n ≈ 30/20 gives wide intervals. A 2/20 FCR is compatible with about 30% at 95% confidence.
- **Corpus:**
  - two of the repositories have few stars and may be partly AI-written;
  - skateshop dominates by size;
  - the gaps in section 3 limit claims about Pages Router, hand-written action wrappers and LLM SDKs.
- **Leakage:** the arm builders see the candidate locators and the code. Their isolation from ground truth rests on process, not enforcement; the owner accepted this. The hash manifest makes a changed answer detectable, not a peek.
- **Tool maturity and version:** Opengrep interfile is four weeks old [V: release dates], and every result holds only for the pinned versions.
- **Environment:** measurements come from one macOS machine, and latency is not portable.
- **No `node_modules`** is a deliberate constraint of the threat model, so the checker results understate what a full install would give.

## 13. Outputs and raw-results layout

All under `prototypes/static-analysis/`. Analysed code is never committed: `corpus.lock` names each repository, its commit, the tarball SHA-256 and the include list.

```
README.md                 how to reproduce; pinned tool versions; sandbox profiles
corpus.lock               repo, commit, licence, tarball sha256, labelling scope
labelling/                instructions, seeded samples, labeller transcripts (after scoring), validator, adjudication log
ground-truth.manifest     sha256 per ground-truth file (committed at freeze)
ground-truth/             committed only after scoring
candidates/               E1 shuffled candidate list (no polarity); E2 sampled file lists
arms/e1-{j0,j1,o1,c0}/    adapters, generators, semantics pack, rules
arms/e2-{t,x,c6,c7}/      extractors and rules
harness/  scorer/         runners, sandbox profiles; scorer with its fixture tests
raw/<arm>/<repo>/         every path or finding, node counts, logs, /usr/bin/time -l output, coverage logs
results/                  scored JSON and tables, generated only by the scorer
```

The conclusions go to `docs/prototypes/static-analysis-e1-e2-results.md`, which includes the filled section 9 table and a row in the index.

## 14. Cost

- No Anthropic API credits and no paid runs.
- Labelling uses the Codex and Antigravity subscriptions through their official CLIs (decision 0012).
- Arm building and adjudication use subscription Claude Code.
- Everything else is local compute: Joern's JVM at about 1 to 4 GB of heap at this scale [V: earlier Joern measurement], and disk for CPGs and tarballs.
- Owner time is spent only on unresolved disagreements and the decision in #80.

## 15. Open questions and changes

**Owner answers (2026-12-10).** They are applied in sections 3, 4, 10 and 12.
1. **Adjudicator:** a separate Claude Code session is acceptable, under the leakage rule in section 4.
2. **Separation:** process separation is enough. Ground truth stays outside every worktree, and its SHA-256 manifest is committed at freeze. No encryption.
3. **Coverage:** no sixth repository.
   - Pages Router is out of scope (decision 0014).
   - The hand-written server-action HOF stays a recorded gap, provisional until M0.
4. **Split:** three held-out and two tuning repositories, accepted.
5. **Reviewer:** Codex is the independent reviewer at R0, R2 and R3. The fallback is a fresh Claude agent that wrote none of the code.

**Departures from the commissioning brief, accepted by the owner (2026-12-10):**
- Three held-out repositories, with higher held-out E1 quotas.
- The type-checker arm became C6 (the TypeScript 6 API on Node), plus C7 (the TypeScript 7.1 native API), kept only if a spike shows it works.
- The coverage gaps in section 3.
- Ground truth outside the repository, with a committed hash manifest.
- K-stitch limited to concatenation at resolved call edges.
- Opengrep anchoring marked as an assumption.
- A longer document than the 5-page aim.

**Changes after review:** none yet.
