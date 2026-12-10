# M2 exit report

Issue #135, part of spec #110. Run on 2026-12-10, macOS, release build, from branch `m2/135` (based on `m2-integration` at `8d62769`). No API credits were used and no paid run was started.

**Result: `scripts/m2-exit-check.sh` passes every condition.** ecom was scored once against its frozen held-out labels. On classes it recognises, the extractor is exact on ecom. It recalls none of ecom's ORM sites or outbound calls. Opengrep credits none of the 13 drawn positive flows and falsely confirms none of the 10 negatives. Unresolved fields change claims on all five repositories, so the type-checker spike (#109) is triggered under the rule in §5.

Each finding is marked **verified** (with the command output or file it rests on) or **assumption**.

## 1. How to re-run, and what was run

```
scripts/m2-exit-check.sh
```

The header of `scripts/m2-exit-check.sh` lists its overrides. The script runs these conditions:

| # | Condition | Result |
|---|---|---|
| 0 | Each of the five checkouts in `/Users/danielrispler/work/appintel-e12-corpus` matches its pinned commit, by the content hash over in-scope files in `prototypes/static-analysis/corpus.json` | pass (verified) |
| 1–4 | `scripts/m1-exit-check.sh`, unchanged: security tests 1–3, 8 and 10–13 by name; **E2 arm X on the tuning corpus does not regress** (condition 2); codu's locators read back; a second run reuses its results | pass (verified) |
| 5 | init → `analyze --deterministic-only` → export on all five repositories through the CLI seam; every claim's evidence locator reads back; no export contains the checkout's path; the second run reuses every extractor and every Opengrep answer, asks 0 and gives identical claims and questions | pass (verified) |
| 6 | ecom scored once against the frozen labels | pass (verified), scored once (§4) |

Condition 5 is the ignored test `m2_exit_check_on_the_development_corpus` (`crates/appintel/src/cli_tests.rs`). It shares the run-and-assert helper `exit_run` with the M1 test. It writes `docs/planning/m2-exit/corpus-summary.json`, the source of every number in §2 and §3.

Condition 6 runs only when `docs/planning/m2-exit/` holds no ecom score yet. ecom is scored once and never again after a change.

**Pins (verified, condition 0):**

| Repository | Commit | In-scope files |
|---|---|---|
| `codu-code/codu` | `4c0de11` | 387 |
| `digitalocean/sea-notes-saas-starter-kit` | `c9385c6` | 164 |
| `sadmann7/skateshop` | `721baa6` | 387 |
| `body-emad1223/ecommerce-platform` | `e0611a5` | 479 |
| `moinulmoin/chadnext` | `1a1f25a` | 138 |

The checkouts are tarball extracts (no `.git`), so each repository is keyed `local:<folder>-<hash>`.

**Development-corpus discipline (verified):** this ticket changed no extractor, rule or catalogue code. The diff touches only `crates/appintel/src/cli_tests.rs` (tests), the script and the documents. Nothing was tuned on skateshop, ecom or chadnext.

## 2. All five repositories

### Timings (verified, final run)

The run uses the real pinned Opengrep 2.1.0, installed by `init` from a local server and checked against its compiled hash.

| | init | first analyze | export | second analyze |
|---|---|---|---|---|
| codu | 0.42 s | 46.5 s | 0.12 s | 1.5 s |
| sea-notes | 0.42 s | 4.2 s | 0.05 s | 0.6 s |
| skateshop | 0.42 s | 145.0 s | 0.27 s | 4.1 s |
| ecom | 0.42 s | 1.2 s | 0.07 s | 0.9 s |
| chadnext | 0.41 s | 1.7 s | 0.02 s | 0.15 s |

Most of each first analyze is Opengrep:
- ecom asks it nothing (0 candidate flows), so its analyze is extraction only.
- skateshop asks 171 candidates over 617 files.

### Claims, evidence and reuse (verified)

| | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| Claims (all `supported`) | 7,963 | 3,482 | 18,644 | 5,136 | 1,413 |
| Evidence records, all read back | 15,621 | 5,623 | 32,788 | 8,087 | 1,880 |
| Extractor locators dropped | 0 | 0 | 0 | 0 | 0 |
| Candidate flows (triggers, sinks) | 133 (15, 686) | 9 (25, 41) | 171 (71, 585) | 0 (27, 274) | 19 (18, 18) |
| Observed by Opengrep / unknown | 7 / 126 | 0 / 9 | 0 / 171 | not run | 7 / 12 |
| Second run: extractors reused, Opengrep reused / asked | 3 of 3, 133 / 0 | 3 of 3, 9 / 0 | 3 of 3, 171 / 0 | 3 of 3, not run | 3 of 3, 19 / 0 |

All 63,999 evidence locators read back. Story 30 holds on all five repositories: the second run reuses every result.

### Claims by type (verified)

| Claim type | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| `access_guard` | 2 | 5 | 0 | 3 | 0 |
| `call_edge` | 4,304 | 2,239 | 12,378 | 2,449 | 582 |
| `compose_datastore` | 1 | 1 | 1 | 2 | 0 |
| `compose_port` | 3 | 0 | 1 | 4 | 0 |
| `compose_service` | 2 | 1 | 1 | 4 | 0 |
| `data_field` | 424 | 27 | 0 | 258 | 32 |
| `data_reaches` | 7 | 0 | 0 | 0 | 7 |
| `datasource` | 1 | 1 | 1 | 1 | 1 |
| `datastore_type` | 2 | 2 | 2 | 3 | 1 |
| `env_key` | 180 | 49 | 69 | 59 | 14 |
| `external_host` | 0 | 1 | 1 | 0 | 2 |
| `implements_endpoint` | 17 | 29 | 72 | 97 | 19 |
| `import_resolution` | 2,192 | 896 | 5,486 | 1,654 | 617 |
| `log_sink` | 96 | 104 | 52 | 163 | 16 |
| `middleware` | 0 | 1 | 0 | 0 | 1 |
| `orm_site` | 422 | 10 | 386 | 217 | 4 |
| `outbound_call` | 144 | 41 | 28 | 7 | 14 |
| `package_dependency` | 141 | 44 | 87 | 115 | 82 |
| `route_handler` | 15 | 29 | 22 | 97 | 9 |
| `server_action` | 2 | 0 | 50 | 0 | 10 |
| `transport_scheme` | 0 | 1 | 1 | 0 | 1 |
| `workspace_package` | 8 | 1 | 6 | 3 | 1 |

**Entities produced** (architecture kinds):

| Kind | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| service | 10 | 2 | 7 | 5 | 1 |
| datastore | 2 | 2 | 2 | 3 | 1 |
| external host | 0 | 1 | 1 | 0 | 1 |
| package | 126 | 44 | 61 | 110 | 82 |
| endpoint | 17 | 29 | 72 | 97 | 19 |
| data field | 424 | 27 | 0 | 258 | 32 |

No third-party, recipient, message-topic, environment, deployed-instance or infrastructure-resource entity is produced (story 11, 31).

## 3. Coverage by support level

Each extractor declares a support level per capability (decision 0010). No capability is declared `supported`: every declared one is `partial`, because none has been evaluated on held-out framework patterns. The declarations are the same on every repository (verified, `corpus-summary.json`; sources in `crates/extractor-ts/src/typescript.rs`, `package_manifest.rs` and `compose.rs`).

| Extractor | Capability | Level | Declared gaps (abridged) |
|---|---|---|---|
| `appintel-extractor-ts` | entry points | partial | middleware only as a `middleware` file, not a Next.js 16 `proxy`; auth guards only next-auth v5 `auth()`, express-jwt and jsonwebtoken `verify`, not local wrappers; `app.use` middleware not linked to routes; Pages Router excluded; no tuning repository uses Express |
| | data model | partial | Drizzle columns need a literal table name and an inline column object; an ORM call with an unresolvable model is `unresolved` |
| | outbound calls | partial | SDKs only for catalogue packages; indirect hand-offs not followed; a client on `this` or a reassigned variable yields its construction only; hosts need a static authority |
| | sinks | partial | log sinks only `console`, pino and OpenTelemetry; pino child loggers and callback spans not tracked; log sinks are not flow destinations |
| | configuration | partial | computed env key names are `unresolved`; datastore bindings need a Prisma datasource or a literal Drizzle Kit config |
| | dataflow confirmation | unsupported | Opengrep confirms flows, not the extractor |
| `package-json` | configuration | partial | `package.json` only; lockfiles are not read |
| `docker-compose` | configuration | partial | literal services and ports per file; no includes, merges or interpolation; datastore types for recognised images only |

**Units examined (verified):**

| | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| Snapshot units / masked (`.env*`) | 524 / 0 | 240 / 0 | 678 / 1 | 509 / 3 | 148 / 1 |
| TypeScript: parsed / excluded / parse errors | 468 / 0 / 0 | 234 / 0 / 0 | 609 / 8 / 0 | 486 / 0 / 0 | 142 / 0 / 0 |
| `package.json` files parsed | 8 | 1 | 6 | 3 | 1 |
| Compose files parsed | 1 | 1 | 1 | 1 | 0 |
| Opengrep: scanned / omitted from interfile graph | 468 / 12 | 234 / 0 | 617 / 0 | not run | 142 / 0 |

### Coverage gaps observed on this run

- **codu's CDK-defined resources (known gap, #110).**
  - Verified: `cdk/lib/storage-stack.ts` and its siblings construct one `rds.DatabaseInstance`, one `dynamodb.Table` and one `s3.Bucket` (`grep` over `cdk/lib`, `cdk/bin`).
  - None of these is a datastore in codu's inventory, which holds 2 datastores, from Compose and the ORM binding. CDK stacks are not parsed in the PoC (`extractors-and-language-coverage.md` §3).
  - The lambdas under `cdk/lambdas/` are analysed as code.
- **skateshop has no data fields, and every one of its ORM sites has an `unresolved` model** (verified: 0 `data_field` claims; 563 of 563 ORM sites).
  - Its Drizzle schema and queries live in `packages/db`. The declared Drizzle gaps cover this.
  - Assumption: the table declarations do not match the literal pattern. Not investigated further, since skateshop is not for tuning.
- **ecom gets no candidate flows** (verified: 27 triggers, 274 sinks, 0 candidates), so Opengrep is not run on it through the CLI.
  - Assumption: its Express handlers call services through class instances, whose call edges stay `unresolved` (2,675 unresolved call-edge targets), so no trigger reaches a sink.
- **External hosts:** codu and ecom have none (verified). Assumption: their outbound destinations are not static authorities; not checked site by site.

## 4. ecom, scored once against the frozen held-out labels

**Inputs (verified):**
- Labels: `/Users/danielrispler/work/appintel-e12-gt/adjudication/ecom-heldout/frozen/accepted-heldout-ecom.jsonl`, with sha256 `c7be9d49…be529` re-checked before scoring. There are 140 accepted labels: 92 facts and 48 flows (#134, `FROZEN.md` beside the file).
- Completion: the two labelling families' rows (`work/codex/completion.jsonl`, `work/claude/completion.jsonl`), merged by `kit/completion.py merge`. Each family has 170 ecom rows, all complete.
- Predictions: the tuning scores' emit path, `crates/extractor-ts/examples/e2_emit.rs` on the pinned checkout.
- Scorers: the existing `prototypes/static-analysis/scorer/e2.py` and `e1.py`.
- E1 candidates come from the frozen allocation's seeded draw (`kit/draw.py`, `labelling/allocation.json`) over ecom's flows, then `crates/engine/examples/e1_emit.rs` with the pinned Opengrep (arm O1).
- Outputs: `docs/planning/m2-exit/ecom-e2.json`, `ecom-e1.json` and `ecom-e1-draw.json`.

### E2 facts, per class (verified, `ecom-e2.json`)

| Class | Precision | Recall | Note |
|---|---|---|---|
| `call_edge` (cross-file) | 15/15 (1.00) | 15/15 (1.00) | 8 unresolved predictions left out of precision, as the scorer rules |
| `call_edge_external` | 8/8 (1.00) | 8/8 (1.00) | |
| `call_edge_same_file` | – | – | no gold, no predictions |
| `env_key` | 8/8 (1.00) | 8/8 (1.00) | |
| `import_resolution` | 28/28 (1.00) | 28/28 (1.00) | |
| `route_handler` | 14/14 (1.00) | 14/14 (1.00) | Express, a framework no tuning repository uses |
| `orm_site` | – (0 predicted) | **0/5 (0.00)** | 3 predictions have `orm: unresolved` and are left out of precision |
| `outbound_call` | – (0 predicted) | **0/8 (0.00)** | |
| `server_action` | – | – | no gold, no predictions |

Coverage: every applicable (file, class) pair is complete (30 of 30 for the fact classes, 10 of 10 for the edge classes). No sampled file failed to parse, and there are 0 contradictory predictions.

Of the 92 fact labels, 86 count. The 6 that do not are outbound calls in files outside the sample (`UserApi.ts`, `AuthApi.ts`, `ChatApi.ts`, `CartApi.ts` ×2, `password-reset/page.tsx`). They are the flow pairs' client-call labels.

**Why the misses (verified by reading the output after scoring; nothing was changed in response):**
- **Outbound calls (0/8).**
  - 6 are RTK Query endpoints (`builder.query`/`builder.mutation` in `CategoryApi.ts`), a client the extractor has no pattern for.
  - 2 are `@stripe/stripe-js` (`loadStripe` and `redirectToCheckout`). The provider catalogue lists the server package `stripe` only.
- **ORM sites (0/5).**
  - `prisma.address.findMany` and `findUnique` (`address.repository.ts:30, 37`) and `productPerformance.ts:19` are emitted with `orm: unresolved`. The client is the default export of a local module (`@/infra/database/database.config`).
  - `tx?.address.create` (`:17`, an optional call on a `Prisma.TransactionClient` parameter) and `prisma.address.delete` (`:43`) are not emitted at all.
  - Assumption: the delete is missed for a reason not identified here. It was not investigated, so as not to tune on ecom.

### E1 flows, Opengrep arm O1 (verified, `ecom-e1.json`)

The draw from ecom alone fills the allocation's ecom buckets: 3 P2, 6 P5, 4 from the any-stratum bucket and 4 X pairs. It also draws the 2 available items of each negative stratum, N1 to N5. The other held-out repositories are not frozen, so their buckets stay empty and every stratum is provisional (`ecom-e1-draw.json`).

| Measure | Result |
|---|---|
| Credited positives | **0 of 13** (13 missed: not confirmed; P2 0/4, P5 0/9; cross-file 0/13) |
| False confirmations | **0 of 10** negatives |
| X halves credited | client 0/4, server 0/4 |
| Evaluable | 23 of 23 |

For comparison, E1 tuning (O1) credited 2 of 12 positives with 0 of 10 false confirmations (`results/tuning/o1-tuning.json`). The held-out result is consistent with accepted risk 2 of decision 0015: low dataflow recall, with no false confirmations.

**Honesty caveats:**
- These are small samples, and the scorer's 95% intervals are wide. The upper bounds of recall are 0.23 for O1, 0.43 for ORM sites (5 items) and 0.32 for outbound calls (8 items).
- The fact precision of 1.00 covers only the classes the extractor recognises on ecom.

## 5. `unresolved` fields that change claims, and #109

**Definition.**
- An `unresolved` field changes a claim when it is a key field of a fact whose claim is built from that key, and its value is `unresolved`.
- The claim key is `add_facts` in `crates/appintel/src/analysis.rs`: for every claim whose target is a fact's key (`ClaimTarget::Value` holding the key as JSON), count each key field equal to `unresolved` (or each `unresolved` element of a list field such as middleware `matchers`). Count it once per evidence site, since each site is one fact with that key.
- Filling such a field changes that site's claim. Either its key changes, or a value target becomes an entity target, such as a function, symbol, endpoint or data field.
- Excluded:
  - `definition` facts, which feed only the structural index and have no standing (model §5);
  - attributes, which are not key fields.
- The count is computed by `unresolved_fields` in `crates/appintel/src/cli_tests.rs` from the exported claims.

**The #109 trigger (rule fixed before the counts were read).**
- U_M3 restricts the count to the classes M3's five requirements read directly (#110 Solution): `route_handler`, `server_action`, `orm_site`, `outbound_call`, `access_guard`, `middleware`, `log_sink`, `data_field`, `datasource`, `compose_service`, `workspace_package` and `package_dependency`.
- #109 is triggered when U_M3 > 0 on any development-corpus repository.
- `call_edge` and `import_resolution` are counted and reported but do not trigger on their own. They reach M3 only through flow candidates, and E2 measured a checker's gain there as marginal: X+C6 gained 3 cross-file edges (decision 0015).
- This rule is a proposal; the owner may override it.

**Counts (verified, `corpus-summary.json`):**

| | codu | sea-notes | skateshop | ecom | chadnext | Total |
|---|---|---|---|---|---|---|
| All classes | 5,853 | 2,048 | 10,184 | 2,708 | 201 | **20,994** |
| `call_edge` `target` | 5,764 | 2,033 | 9,614 | 2,675 | 191 | 20,277 |
| `import_resolution` `target` | 37 | 1 | 7 | 11 | 6 | 62 |
| `env_key` `name` | 0 | 2 | 0 | 0 | 0 | 2 |
| **U_M3** | **52** | **12** | **563** | **22** | **4** | **653** |
| `orm_site` `model` | 50 | 0 | 563 | 0 | 0 | 613 |
| `orm_site` `orm` | 0 | 10 | 0 | 22 | 4 | 36 |
| `outbound_call` `package` | 2 | 2 | 0 | 0 | 0 | 4 |

**Verdict: #109 is triggered.**
- U_M3 is above 0 on all five repositories. Every M3-class unresolved field is an ORM site's model or ORM, or an outbound call's package, which are the inputs of requirements 3, 9 (deletion paths per datastore) and 6, 13 (recipients and transfers).
- ecom shows the cost directly: 3 of its 5 labelled ORM sites are emitted with `orm: unresolved` and so do not count (§4).
- Assumption: a type checker can fill these fields. ecom's client is a typed `PrismaClient` default export, and skateshop's Drizzle queries name typed tables. Whether one does is #109's question.

## 6. K-stitch spike (#108)

The spike was never run during M2. Under story 28 a "go" arriving before M2's core tickets closed would have added an integration ticket to M2. There was none, so **its integration did not join M2, and the spike moves to the backlog**. M2's exit did not wait for it.

This ticket did not touch GitHub. **The owner should label or comment on #108 to record the move.**

## 7. Redaction and remaining known gaps

- **Redaction is best-effort** (threat model §6).
  - It uses gitleaks v8.30.1 rules with their entropy thresholds, plus email, phone, IBAN and Luhn-checked card numbers. File paths are not redacted.
  - On this run it redacted 0 values on each of the five repositories (verified: the `redaction` coverage count). `.env*` files are masked before extraction: 1 on skateshop, 3 on ecom, 1 on chadnext.
  - A value that no rule matches is not redacted.
- **Oxc and resolver reads have no per-file size or time limit** (threat model §11). The artifact parsers have a 1 MiB limit.
- **sea-notes' S3 client on `this.client`** is not resolved. Its `send` calls and `getSignedUrl` hand-off are not SDK calls; only its construction is recorded.
- **ORM operators reached through re-exports or local wrappers** are not recognised for the sink extent (#132), and outbound calls keep their whole extent.
- **AWS CDK stacks are not parsed** (codu, §3).
- **Held-out patterns seen on ecom:**
  - RTK Query clients;
  - the browser Stripe SDK `@stripe/stripe-js`, absent from the catalogue;
  - a Prisma client imported from a local module (`orm: unresolved`);
  - optional-chained transaction clients.

  These are recorded for after M2. Fixing them is tuning on held-out code, which #110 forbids until the labels are spent, and the ecom labels are now spent.
- **No capability is declared `supported`** until held-out patterns are evaluated (§3).

## 8. Acceptance criteria (#135)

| Criterion | Result |
|---|---|
| All five repositories complete; every claim traces to evidence whose locator reads back | pass (verified, §2: 63,999 locators) |
| ecom's score is recorded once, per class | pass (verified, §4) |
| Report: claims by type, coverage by support level (including codu's CDK gap), unresolved fields that change claims (#109 trigger), reuse on a second run, timings | pass (§2, §3, §5) |
| E2 arm X tuning scores do not regress (`scripts/m1-exit-check.sh` condition 2) | pass (verified: equal to the reference in every class) |
| K-stitch (#108) outcome recorded, joined M2 or moved to the backlog | recorded: not run, moved to the backlog (§6); GitHub label left to the owner |
| `docs/planning/status.md` updated | done |
