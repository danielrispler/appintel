# Static-analysis experiments E1 and E2: pre-registered protocol

Status: draft, revision 3 (after Codex re-review, 2026-12-10). See “Stopped” below for the run status. Date: 2026-12-10.

- **Tickets:** corpus and ground truth [#74](https://github.com/danielrispler/appintel/issues/74), E1 [#75](https://github.com/danielrispler/appintel/issues/75), E2 [#76](https://github.com/danielrispler/appintel/issues/76). This feeds the decision ticket [#80](https://github.com/danielrispler/appintel/issues/80).
- **Mandate:** decision 0014 (`../decisions/0014-audit-remediation-narrower-poc-and-reopened-decisions.md`, rules 4 and 7).
- **What it answers:** the weaknesses in `../reviews/2026-12-10-audit-assessment.md` §2 (Joern) and §3 (structural extraction).
- **Code:** the kit, the scorer and its fixtures are in `prototypes/static-analysis/` (README there). Where this document and the code disagree, this document governs and the code is fixed.

Marks: **[V]** verified (command, file or source named), **[VC]** vendor claim, **[A]** assumption, **[P]** proposal.
- A change after review is recorded in section 15 with its date and reason.
- A change made after any held-out result has been seen is reported as post hoc. It never feeds the decision.

## 1. Decisions fed and questions

| Decision | What could change |
|---|---|
| 0003 | Rule 2 (Joern as the only flow confirmer), rule 3 (how type-dependent facts are met without our own type resolver), rule 4 (Opengrep "not in the PoC") |
| 0010 | The substrate under the TS/JS extractors, and the support level declared per capability |
| 0006 | The method table in `../knowledge/verification.md` §1 (section 9 here) |

Decision 0014 has already narrowed the PoC:
- TS/JS only;
- Next.js App Router with server actions, Express, Prisma, Drizzle;
- macOS only.

Pages Router is out of scope. Decision 0014 also makes this corpus the development set and reopens decisions 0003 and 0010.

- **Q1 (E1).** Which engine or combination confirms a candidate personal-data flow in this stack? At what recall and false-confirmation rate, cross-file and cross-component?
- **Q2 (E1).** Do the engines add value over an intraprocedural def-use control on the same intra-function candidates?
- **Q3 (E2).** Which smallest deployable combination of tree-sitter, Oxc and a TypeScript checker extracts each gated fact class at P ≥ 0.90 and R ≥ 0.80 on held-out code?
- **Q4 (E2).** Per class, how many facts need types, and does a checker without `node_modules` recover them?
- **Q5.** Do distinct declarations collide under the proposed identity (path, qualified name, kind, receiver)?
- **Q6.** What does each method establish, and where does it silently lose coverage?

## 2. Hypotheses

All are judged on held-out results, pooled over the held-out repositories, as point estimates.

| Id | Hypothesis | Supported / falsified |
|---|---|---|
| H1 | Joern with default semantics (J0) over-confirms | Supported if FCR > 0.20; falsified if FCR ≤ 0.10; between the two is an inconclusive band |
| H2 | A minimal semantics pack (J1) brings FCR to ≤ 0.10 for at most 3 fewer credited positives than J0 | Falsified if FCR > 0.10 or J1 credits more than 3 fewer |
| H3 | J1's recall on cross-file positives is ≥ 0.60 | Falsified below 0.60 |
| H4 | Opengrep interfile (O1) credits at least as many cross-file positives as J1 minus 2, at FCR ≤ 0.10 | Falsified otherwise |
| H5 | On intra-function candidates, C0 credits ≥ 80% of what the best engine credits | Falsified below 80% |
| H6 | Anchoring on the candidate locator keeps drift (section 7) at ≤ 5% of loosely confirmed positives | Falsified above 5% |
| H7 | X (Oxc alone) qualifies for routes, server actions, ORM sites, environment keys and import resolution | Falsified if any of these classes fails (insufficient classes are not judged) |
| H8 | For outbound calls and call edges, more than 10% of gold facts need types, and a checker combination recovers ≥ 80% of that subset | Falsified otherwise. Diagnostic only, never a selector |
| H9 | T is never more than 3 points better than X on any class | Falsified otherwise |
| H10 | Collisions affect ≤ 0.5% of emitted definitions | Falsified above |
| H11 | The HTTP matcher reaches pair precision and pair recall ≥ 0.80 on the storefront/API system | Falsified otherwise. Holds for that system only |

## 3. Corpus

- **Screening.** All five repositories are public, permissively licensed, not forks [V: `gh api repos/<repo>`, `fork` false], and not official framework examples. They were screened for derivation from saas-starter by the fork flag and an idiom check: none contains `validatedActionWithUser`, `getTeamForUser` or `ActivityType.SIGN_UP` [V: grep of the pinned tarballs]. The screen does not prove the absence of derivation.
- **Pinning.** Commits and in-scope content hashes are pinned in `prototypes/static-analysis/corpus.json` [V: `kit/corpus.py fetch --pin`, 2026-12-10].
- **Scope.** The scope is production code (`.ts/.tsx/.js/.jsx/.mjs/.cjs`). It excludes tests, e2e, scripts, seeds, migrations, `public`, dot-directories, `*.d.ts`, tool configs and the per-repository exclusions in the lock.

| Repo | Commit | Licence | Files in scope | Why | Role |
|---|---|---|---|---|---|
| codu-code/codu | `4c0de11` | Apache-2.0 | 387 | Production community site: App Router, Drizzle, tRPC, a next-safe-action client, barrels, `@/` alias, AWS SDK (Bedrock, DynamoDB), PostHog, nodemailer, CDK lambdas | tuning |
| digitalocean/sea-notes-saas-starter-kit | `c9385c6` | MIT | 164 | Prisma behind a database factory; hand-written HOF route wrappers (`withAuth`, `withStripeAuth`); `baseUrl` imports; Stripe, Resend, OpenAI; password hashing | tuning |
| sadmann7/skateshop | `721baa6` | MIT | 387 | Turbo monorepo with Drizzle in a workspace package, 24 `"use server"` files, Stripe and Clerk webhooks, Stripe Connect, Resend, uploadthing | **held-out** |
| body-emad1223/ecommerce-platform | `e0611a5` | MIT | 479 | **Multi-component:** a Next.js storefront calls an Express API, mostly through RTK Query endpoint definitions and once directly over axios. The API has `app.use(prefix, router)`, `asyncHandler`, service and repository modules, Prisma, BullMQ, Stripe, nodemailer, bcrypt, winston. *Corrected 2026-12-10:* `tsyringe` is a declared dependency but is not used; no file uses `@injectable` or `container.resolve` [V: grep of the pinned tree] | **held-out** |
| moinulmoin/chadnext | `1a1f25a` | MIT | 138 | Prisma, server actions wrapped by next-safe-action, a `~/` alias, Stripe, Resend | **held-out** |
| juice-shop | `bbcf269` | MIT | 119 | Express tuning only. No new labels; its 10 earlier flow labels may be used for tuning | tuning (secondary) |

- **Gaps** [V for absence in these five]:
  - **Hand-written HOF around a server action.** This is a recorded gap. Unwrapping is measured on route-handler HOFs and Express `asyncHandler`, and the server-action case stays provisional until M0.
  - **No LLM SDK in the held-out repositories.**
  - **GraphQL calls** in the storefront are out of this experiment.
- **Exclusion list for M0:** the five repositories, at any commit, their forks, and juice-shop. M0 carries the list. M0's own check that its held-out framework patterns are disjoint from these is still outstanding.

## 4. Ground truth

### 4.1 Independence

- **Where it lives.** Ground truth sits in `$SA_GT_DIR`, outside every worktree. At freeze, its SHA-256 manifest is committed (`ground-truth.manifest`, tag `sa-gt-freeze`), and the files themselves are committed after scoring. The owner judged process separation enough (2026-12-10).
- **Leakage rule.**
  - The adjudicating session never builds or tunes an arm.
  - No arm-building session reads held-out ground truth or held-out code before release.
  - Builders get the tuning ground truth and the tuning repositories only.
- **Workspaces and roles.** Arm builders work in a tuning-only workspace. It holds the tuning repositories and has no `$SA_GT_DIR` and no held-out code. The **runner** (the coordinating session, never an arm builder) owns `$SA_GT_DIR` and is the only one who runs a release.
- **Release gate.** `kit/freeze.py release --exp e2|e1` runs separately for each experiment, E2 first. It refuses unless all of the following hold:
  1. the experiment's `arms/<exp>/` and `methods/<exp>/` exist and are non-empty;
  2. `freeze/<exp>-freeze.json` is identical to its copy at tag `sa-<exp>-freeze`;
  3. the experiment's frozen tree still hashes to the recorded value;
  4. `freeze/<exp>-r2.json` records a passing R2 sign-off for that tree;
  5. the scorer fixtures pass;
  6. `ground-truth.manifest` matches its copy at tag `sa-gt-freeze` and the files in `$SA_GT_DIR`;
  7. for E1, the supplied E2 edge output matches the hash the runner pinned after E2's release (`kit/freeze.py pin-e2-edges`, which refuses before any E2 release). A file that merely exists fails.

  When it passes, it fetches the held-out repositories and copies only that experiment's inputs. E2 gets none: the E1 candidate list stays sealed. E1 gets its candidate list. It then logs the experiment id, the hashes, the reviewer and the E2 edge hash. Fixtures cover every refusal.
- **Labellers.** Codex (`codex exec`, model `gpt-6.2-astra`, reasoning medium, read-only sandbox, ChatGPT sign-in) and Antigravity (`agy -p`, model `gemini-4-carbon-high`, plan mode, terminal sandbox, file tools only). Both run on subscriptions with every API-key variable removed (`kit/labelrun.py`). Both work from the source alone. The adjudicator is a separate Claude Code session (owner, 2026-12-10).

### 4.2 Labelling scope and sample

- **E2 facts** are labelled exhaustively in a seeded, stratified sample of **30 production files per repository**: **150 files** in all, 90 of them held out (`kit/sample.py`, seed recorded).
  - **Strata** are assigned by the first matching rule:
    - Next.js `route.ts`: 4 files;
    - `"use server"` file: 6;
    - Express routes or controllers: 6;
    - data access (db, prisma, services, models, schema): 6;
    - env or config: 2;
    - other: the rest.
  - **Shortfalls:** a short stratum gives its places to "other". The sample is drawn when labelling starts, after this protocol's re-review.
  - **Rank:** each sampled file gets a stratified rank, round-robin over the strata in seeded order.
  - **Edge classes:** `call_edge` and `import_resolution` are labelled only on ranks 1 to 10 per repository (50 files), because they are dense.
  - **Context reads:** labellers may read any file to resolve a fact, and label only units inside sampled files.
- **E1 flows** may come from anywhere in the scope.
- **Completion records** (`kit/completion.py`).
  - Each family keeps one row per sampled file and applicable class, marked complete with its fact count. Zero is an explicit answer. Unfinished rows stay incomplete. `check` verifies the counts against the family's labels.
  - A file and class is complete in the ground truth only when **both** families completed it.
  - Scoring uses only complete file-class pairs, for gold and predictions alike, so predictions in unfinished files are never charged to precision.
- **Deadline rule** (frozen):
  - **Coverage** = complete file-class pairs / applicable pairs, per class, pooled over the held-out repositories.
  - Coverage below 0.80 makes the class **inconclusive**.
  - Coverage from 0.80 up to 1.0 makes it **provisional**: it is scored on the complete files.
  - E1 strata still underfilled at the deadline are provisional (section 4.5). Nothing is padded.
- **Timed batch and shrink rule.**
  - **The batch.** Before any held-out labelling, both families label 4 files per tuning repository under a timer, inside the two-day box: ranks 1 and 2 (edge-labelled: all seven classes) and ranks 11 and 12 (ordinary: five classes). That is 8 files per family. Each file runs as its own invocation, one family's files in sequence.
  - **Two rates.** `e` is the slower family's mean wall minutes per edge-labelled file. `o` is its mean for ordinary files.
  - **Budget.** Fact labelling gets 480 minutes per family. The cost of ranks 1..n in one repository is `min(n, 10) × e + max(0, n − 10) × o`, and n is the largest value up to 30 whose cost over five repositories fits the budget.
  - **Shrink.** If n is below 30, every repository's sample is cut to ranks 1..n by `kit/sample.py --shrink-edge-rate e --shrink-plain-rate o`. This rule is frozen. Ranks keep the strata balanced, the edge subset stays at ranks 1 to 10, and the batch's files stay in the sample.
  - **Floor.** If fewer than 15 files fit, labelling stops and the owner is asked before any held-out file is labelled.
- **Time:** at most 2 working days for both families together, including the timed batch, cross-check, validation and adjudication.

### 4.3 Procedure

1. **Facts.** Both families label the sample independently (`labelling/instructions/facts.md`). `kit/agree.py facts` matches their labels one-to-one under the section 7 rules.
   - Matching unit and key is not enough. The **decision-bearing attributes** must agree too: `needs_types`; for outbound calls, `target_route` (internal, external or unresolved, and which route) and `method`; for call edges, `edge_scope`.
   - A difference in any of them, and every item only one side labelled, goes to adjudication.
2. **Flows.**
   - Each family proposes flows (`instructions/flows.md`), at least 1.5 times each stratum's quota.
   - Every proposal goes **blind** to the other family as a packet (`kit/agree.py packets`): endpoints, fields and the question only. The other family answers flow, no flow, transformed or unsure, and lists the functions crossed.
   - **Agreement rules:**
     - a positive needs `flow` and the same files crossed;
     - an N2 negative needs `transformed`;
     - other negatives need `no_flow`.
   - Anything else is adjudicated.
   - Accepted proposals for the same endpoints that differ in polarity, stratum, transformations or required crossings are **reconciled before the draw**. `kit/draw.py` refuses until the adjudicator rejects or edits one of them. ID order never decides.
3. **Ingest** (`kit/ingest.py`).
   - Labellers quote each unit's exact text with an approximate line and column, because models count columns badly.
   - Ingest snaps each quote to the exact span of its nearest occurrence within ±3 lines. A quote that does not occur there is rejected and makes that class incomplete for that file. It is never guessed.
   - The text hash is computed from the labeller's own quote.
   - No analysis tool takes part.
4. **Validation.** Every label is validated deterministically (`kit/validate.py`):
   - the file exists at the pinned commit and is in scope or in the sample;
   - the span is valid and its text hash matches;
   - the source expression text matches the span;
   - the per-class unit text matches the key (action name, Next.js method, env key);
   - a repository target's symbol occurs in its file;
   - the cross-file flag agrees with the endpoint paths.
5. **Adjudication.**
   - It covers every disagreement, plus the **audit roster**: a seeded 20% of agreed items per class or stratum, at least one, written to `audit_roster.jsonl`.
   - `finalize --batch` takes each agree run's directory. It refuses if any batch lacks its roster, if a roster is not the seeded roster of that batch's agreed items, or if any disagreement or roster id has no decision.
   - If more than 10% of a group's roster is wrong, every agreed item of that group is adjudicated.
   - Every decision carries code-backed reasoning.
   - Items the adjudicator cannot settle are **unresolved**. They are excluded from binary scoring and counted.
6. **Draw.** `kit/draw.py` draws the final flows from the accepted pool, per frozen bucket (`labelling/allocation.json`), with a seeded shuffle. It then writes the label-blind candidate lists: candidate id, repository, source and sink (kind, span, field) only, shuffled, with neutral ids. There is no stratum, half or item marker, because halves are always positive.

### 4.4 Label units

These are fixed in `kit/schema.py` and the instructions.

- **Coordinates.**
  - Paths are repository-relative POSIX paths.
  - Lines are 1-based. Columns are 1-based Unicode code points.
  - Spans are half-open.
  - `text_sha256` is the SHA-256 of the span's exact text.
- **The E1 question.** Does the value at the source reach the sink **unchanged**? Unchanged allows copy, field access, destructuring, spread, serialisation, and validation that returns its input. Hashing, pseudonymisation, encryption and truncation are not unchanged. Every item carries `allowed_transformation: unchanged`.
- **Source.** `expression` (the exact expression), `parameter`, or `jsx_field` (the form input's `name` attribute).
- **Sink.** `call_argument` (the exact argument), `argument_property` (the exact property value inside an object argument), or `action_parameter`, for TSX form → server action.
- **The rest of a flow label:**
  - each end names its tracked `field`;
  - `forbidden_spans`: the calls that transform the tracked value;
  - `required_crossings`: call sites that **every** valid route passes through;
  - `hops`: informative only.
- **Alternative valid paths** are accepted automatically: any path that meets the four conditions in section 7 counts.
- **A negative** carries a short code-backed `reason` and at least one `reason_span`, saying why no unchanged route exists in the repository. Negatives are natural code, never edits.
- **A cross-component pair** has one identity on the wire. Both halves carry an identical `pair` record: id, client call span, route span, `route_key` (method and full path), and `wire_field`.
  - The client half's sink field and the server half's source field must both equal `wire_field`.
  - The schema, the draw and the stitch scorer all refuse a pair that breaks this. A client sending `email` and a server forwarding `userId` is never a pair.
- **The H11 roster** has two parts:
  - every `fetch`/`axios` call in the storefront's sampled files, labelled with `target_route`;
  - the client call of every drawn pair, labelled the same way. Outside the sample it carries `attrs.roster_only: true`, and the validator accepts it only as an outbound call with an internal route target.

  Labellers label the client call of every *proposed* pair. The scorer admits a roster-only call only when it belongs to a *drawn* pair, so the H11 denominator is the sampled calls plus the drawn pairs. Roster-only calls never enter E2 scoring.

  At R1, every drawn pair's client call must be on the roster with a `target_route` that matches the pair's route (`stitch.pairs_off_roster`). So the four X pairs always contribute internal gold pairs to H11.

### 4.5 Allocation and counting

The allocation is frozen in `labelling/allocation.json`.

**Held out** (pooled over the three held-out repositories):
- **30 positives.**
  - P1, server action → wrapper → ORM write: 6.
  - P2, handler → service → SDK or logger: 6.
  - P3, TSX form → action parameter: 4.
  - P4, alias and re-export or workspace package: 4.
  - P5, Express handler → separate service or repository module → Prisma, cross-file (Amendment A2: no dependency injection required): 6.
  - Any stratum: 4.
  - P1, P4 and P5 draw cross-file items only, which gives at least 16 cross-file positives (53%).
- **20 negatives:** N1 to N5, 4 each. Another 10 are drawn only if labelling time allows.
- **4 cross-component pairs**, from the storefront and its API.

**Tuning:** 12 positives and 8 negatives.

**Counting rules:**
- A cross-component pair counts **once**, as a cross-component positive, for the stitch metrics.
- Its two halves are **segment items**: they are scored for half recall and are not among the 30 positives.
- Duplicates (same source span, sink span and half) collapse to one item.
- At most 2 items may share a source span.
- An underfilled bucket marks its strata provisional.
- If the held-out pool ends below 30/20 after adjudication, E1 is inconclusive for the strata affected.

## 5. E1 arms and procedure

- **Inputs:** the candidate list.
- **Isolation:** every arm runs under a macOS `sandbox-exec` profile with no network and the corpus read-only (decision 0008).
- **Knobs:** the frozen knobs are in `config/e1.json`.

| Arm | Configuration |
|---|---|
| J0 | Joern v4.0.705, one CPG per component, call depth 4, path limit 20, sink receiver excluded, **default semantics**. The template is generated from the locator: the source node is the expression whose position lies in the source span; the sink node is the argument (or property value) in the sink span. Every anchored path is reported |
| J1 | J0 plus a semantics pack written on tuning code: transformations from the shared catalogue do not pass argument to return; ORM builder, SDK client, logger and context receivers do not carry argument data to later calls |
| O1 | Opengrep v2.1.0, `--enable-interfile --dataflow-traces --json`, rule option `taint_interfile: true`. Sanitisers come from the same transformation catalogue. Rules match patterns, not locations [A: from the rule syntax], so findings are filtered to those whose trace starts in the source span and ends in the sink span. That filtered set is O1's answer |
| C0 (control) | Below. Never eligible |
| K-and, K-or | J1 with O1, combined per candidate (section 7). Computed from raw results |
| K-stitch | J1 segments chained over pinned E2 call edges (below) |

**C0** is implemented on Oxc semantic. It is committed and tagged `sa-c0-pin` **before any J1 or O1 tuning starts**, and it is not changed after that. It works only inside the function that encloses the source:
- The tracked set starts with the binding(s) declared by the statement whose initialiser contains the source span, or with the source parameter.
- Statements are processed in source order, ignoring control flow:
  - a declaration or assignment whose right-hand side references a tracked binding adds the target;
  - an assignment without one removes it (reassignment kill);
  - a binding declared in an inner scope is a distinct symbol (shadowing).
- C0 confirms when the sink span contains the source span or a reference to a tracked binding. It knows no transformations. Its path is [source, sink].

**Fairness between J1 and O1:**
- Each gets at most 1 working day of tuning.
- Both use one shared transformation catalogue, written from the tuning code and library documentation.
- Depth, path limit and `--interfile-depth` are frozen in `config/e1.json` before release.
- At R2, a real tuning candidate must show that O1 emits the dataflow trace strict scoring needs. The scorer's synthetic no-trace fixture establishes only how the scorer behaves. If O1 emits no trace, its confirmations score as `confirmed_no_trace` and earn no recall.
- The actual `--interfile-depth` is written into `config/e1.json` before the E1 freeze.
- A TSX or server-action fallback is not part of this experiment. It is the lightweight complement reserved by decision 0010 rule 6.

**K-stitch segment generator** (label-blind, in `methods/e1/`, frozen with the E1 arms):
- **Input:** the candidate endpoints plus E2 arm X's pinned held-out output, meaning its call edges and definition spans. The output's hash goes into E1's release record.
- **Chain search:** from the function enclosing the source to the function enclosing the sink, over resolved repository call edges, at most 3 edges deep and at most 20 chains, shortest first. A truncated search is `bound_hit`.
- **Segments:** source → an argument of the first call; then the matching positional parameter → an argument of the next call; then the last parameter → sink. Rest and destructured parameters map as whole parameters.
- **Execution:** each segment is a J1 anchored query.
- **Answer:**
  - a chain is confirmed when all its segments are;
  - the answer is confirmed if any chain is;
  - it is unknown if no chain is confirmed and some segment is unknown;
  - otherwise it is not confirmed.
  - Paths are the concatenations.
- **If X's held-out edges are not pinned by the end of E1 day 2**, K-stitch is not run and is reported as such.

**HTTP matcher** (label-blind, in `methods/e1/`):
- **Input:** E2 arm X's output for the storefront: outbound `fetch`/`axios` calls with method and URL template, and the API's route facts.
- **Normalisation:** drop the scheme and host, write template and `:param` segments as `:p`, and drop any trailing `/`. Case is kept.
- **Matching:** methods must agree, and an unknown method matches any. Then either the templates are equal, or a client template of at least 2 segments equals the route template's trailing segments.
- **Output:** every matching route is predicted. Plausible wrong matches therefore count against precision.

**Procedure.**
1. **Pre-run checks**, at most half a day in total:
   - jssrc2cpg's default exclusions are overridden by an explicit include list. `ecom/src/server/src/docs` would otherwise be dropped silently;
   - check O1's trace output, TSX parsing and tsconfig `paths` reading on one tuning file;
   - list the helper binary and JDK licences.
2. **Tune, then freeze:** tune on the tuning repositories, freeze (`kit/freeze.py arms --exp e1`, tag `sa-e1-freeze`), and record a passing R2 in `freeze/e1-r2.json`.
3. **Release and run:** release (`kit/freeze.py release`), then run every arm on the held-out candidates. Each run is a cold start followed by fixed batches of 10.

## 6. E2 arms and procedure

**Gated classes.** The units and keys are in section 7.
- route handlers: Next.js App Router `route.ts`, and Express including mount prefixes;
- server actions, including wrapped ones;
- ORM query sites with their model or table;
- environment keys;
- outbound calls, including `new Stripe()`, and endpoints defined through declarative API clients (RTK Query endpoints, tRPC client calls and similar, Amendment A2);
- **cross-file call edges:** calls whose target is defined in the repository in a *different* file, such as `createUser(data)` in `app/actions.ts` → `repo:lib/users.ts#createUser`. Same-file calls (`formatPrice(x)` → `repo:lib/utils.ts#formatPrice`, called in `lib/utils.ts`) and external import-bound calls (`z.object(...)` → `ext:zod#z.object`) are labelled and scored as their own populations. They are reported and never gated. Labels carry `attrs.edge_scope`, which the validator derives from the target and checks, and the scorer splits by it;
- import resolution through aliases, `baseUrl`, re-exports, renamed defaults, `.js` to `.ts` and workspace packages.

**Applicability.** `.js/.jsx/.mjs/.cjs` files are in scope, and so are `require(...)` and dynamic `import(...)`. `new` expressions are call edges, and SDK construction is an outbound call. These are out:
- an external call edge where the callee is not bound by an import (calls on values of external types count as outbound calls);
- JSX element usage;
- GraphQL;
- Pages Router.

**Isolation.** Every component runs without `node_modules`, with no network, and never executes project code (decision 0008).

**Deployable combinations**, frozen in `config/e2.json`, smallest dependency set first:

| Combination | Components and hosts | Merge |
|---|---|---|
| X | Oxc parser, semantic and resolver; native (Rust) | as emitted |
| T | tree-sitter queries plus oxc_resolver; native | as emitted |
| TX | tree-sitter and Oxc; native | each class comes from exactly one component, fixed from tuning scores before release; no union |
| X+C7 | X plus the TypeScript 7.1 native API (`typescript/sync`); Node host assumed [A] | fill-unresolved |
| X+C6 | X plus the TypeScript 6 compiler API (`typescript@6` or `@typescript/typescript6`) on Node | fill-unresolved |

- **Fill-unresolved:**
  - X emits a key field as `unresolved` when it cannot settle it;
  - the checker is queried at that unit, and its answer replaces only that field;
  - the checker never adds, removes or overrides facts;
  - identical unit-and-key duplicates collapse.
- **C7's place in the cost order.** C7 stays ahead of C6 only if a half-day spike drives the native checker without Node. Otherwise C6 comes first. If the spike fails, C7 is dropped. The order is recorded in `config/e2.json` before the freeze.
- **TypeScript 7 status** [V]: `microsoft/typescript-go` was archived on 2026-08-31 after TypeScript 7.0.2. 7.0 "does not ship with an API", and 7.1 RC (2026-12-04) adds one that is not yet called stable [VC: TypeScript 7.0 and 7.1 RC announcements].

**Procedure.**
- Rules key on framework APIs, never on repository identifiers. A grep guard rejects any identifier defined in only one corpus repository (decision 0010 rule 3).
- Each combination emits facts, a per-file parse manifest, and raw declarations for the identity check.
- Tune on the tuning repositories, freeze, pass R2, release, run, and score each combination on what it emits.

## 7. Metrics

All results are pooled over the held-out repositories and reported per repository too. Gates use point estimates. 95% Wilson intervals are shown with every k/n. Implementation: `scorer/`.

**E1 candidate outcome.**
- **Answer.** Each arm gives one final anchored answer per candidate: `confirmed`, `not_confirmed`, or `unknown`. Unknown has a reason: missing anchor, skipped, bound hit, error, or timeout. A missing row is unknown. A timeout is never a rejection. Two rows for one candidate are refused as an input error.
- **Valid path.** A path is valid for a positive when all four hold:
  - its first node lies in the source span;
  - its last node lies in the sink span;
  - no node lies in a forbidden span;
  - every required crossing contains a node.
- **Positive result:**
  - `credited`: confirmed, with at least one valid path;
  - `confirmed_invalid_trace`: confirmed, but no path is valid;
  - `confirmed_no_trace`: confirmed, with no path;
  - `missed`;
  - unknown.
- **Negative result:** `false_confirmation` (confirmed), `correct_rejection`, or unknown.
- **K-and** credits only if both arms credit, and confirms a negative only if both do. **K-or** credits or confirms if either does. Unknown propagates unless the other arm settles the answer.

**E1 metrics.**
- **Recall** = credited / all resolved positives. Unknown counts as a miss. It is reported cross-file, per stratum, and for client and server halves.
- **False-confirmation rate (FCR)** = false confirmations / evaluable resolved negatives. Unevaluable negatives are reported. FCR measures false confirmations among *selected* negatives. It is not a production false-positive rate.
- **Evaluable share** = evaluable / all resolved candidates. It must be ≥ 0.90 to qualify.
- **N2 evaluability** = evaluable N2 negatives / N2 negatives, reported for every arm. If it is below 0.75, the hashing gate is **untested** and the arm does not qualify. This stops an arm passing "no hashed value confirmed" because its N2 runs timed out.
- **Diagnostics**, each shown as k/n:
  - pre-filter hits;
  - **drift** = loosely confirmed positives (pre-filter hits > 0) that are not credited, over loosely confirmed positives;
  - result classes;
  - unknown reasons;
  - false confirmations per negative stratum;
  - path counts and matched node counts.
- **Control comparison:** credited and false-confirmed counts of C0 and of each engine on the same intra-function candidates.

**Stitching.**
- **Pair precision** = correct predicted (client call, route) pairs / predicted pairs on roster calls. The roster is defined in section 4.4. Roster calls include external targets, so a wrong match to an external call counts as false. Duplicates count as false. Predictions on calls off the roster are counted and ignored.
- **Pair recall** = gold internal pairs recovered / gold internal pairs on the roster.
- **End-to-end:** a cross-component pair counts when all of these hold:
  - its halves agree on route identity and wire field;
  - both halves are credited;
  - its (client call, route) pair was predicted.

  Inconsistent pairs are counted and never recovered.
- These results hold for this one system only.

**E2.**
- **Units and keys.** A fact's unit is a span. Its key, compared exactly with case preserved, is:
  - route: framework, method, full path;
  - action: name;
  - ORM: orm, model or table name, operation;
  - env: name;
  - outbound: client, package, operation;
  - call edge and import: target.
- **Matching** is one-to-one between facts of the same class whose units overlap and whose keys are equal. Pairs are taken greedily by start distance, then end distance. So:
  - a duplicate prediction matches once;
  - each same-line sibling needs its own prediction;
  - a router mounted twice needs both keys.
- **Unresolved keys:**
  - gold with an unresolved key is ineligible and counted;
  - a prediction with an unresolved key is counted and left out of the precision denominator.
- **Scope.** Only facts in sampled files count, and edge classes only in the edge subset. Only file-class pairs complete in the ground truth count (section 4.2), for gold and predictions alike.
- **Call-edge populations.** `call_edge` (cross-file, gated), `call_edge_same_file` and `call_edge_external` are scored separately. Unresolved call edges count against the gated population.
- **Parse manifest.** It is **required** for a decision run. Predictions in a sampled file the manifest does not report as parsed are dropped and counted as contradictory. Gold facts there stay in recall as misses.
- **P and R.** P = matched / resolved predictions. R = matched / eligible gold. An empty denominator gives "n/a": no predictions fails the class, and no gold makes it insufficient.
- **Diagnostics:**
  - recall on the `needs_types` subset of each class;
  - per-class coverage;
  - the not-parsed files.

**Identity.**
- The check runs on raw declaration spans, before any identity-keyed deduplication.
- Overload signatures fold into their implementation. Interfaces and namespaces sharing an identity are merges, not collisions.
- Collision rate = definitions sharing an identity with another distinct span / emitted definitions.
- Held-out results are reported separately, with the repository filter stated and the emitting arm named.

**Cost and coverage.**
- **Timings:** build (CPG or index), load, cold first answer, and a fixed batch of 10.
- **Memory:** peak RSS of the whole process tree, sampled from the process group every 100 ms.
- **Conditions:** one Mac, with no other E1 or E2 job running during timed runs.
- **Coverage:** a per-file parse manifest (parsed, parse error, excluded, not seen), and per-candidate unknown reasons. Limit hits that cannot be observed are recorded as unknown.

## 8. Decision criteria

The criteria are frozen in `config/e1.json` and `config/e2.json` and applied by `scorer/decide.py` to held-out results only.

**E1 decision table.**

| Step | Rule |
|---|---|
| Eligible | J0, J1, O1; K-and and K-or (J1 with O1); K-stitch. C0 never |
| Absolute gates, applied to every eligible arm | recall ≥ 0.70; cross-file recall ≥ 0.60; FCR ≤ 0.10; no N2 (hashed or pseudonymised) negative confirmed, with N2 evaluability ≥ 0.75; evaluable share ≥ 0.90 |
| Best single | Among qualifying J0, J1 and O1, by the tie order |
| Combination increments, baseline = best single | K-and: at least 2 fewer false confirmations. K-or: at least 3 more credited positives. K-stitch: at least 2 more credited cross-file positives |
| No single qualifies | A combination that passes the gates is eligible without an increment |
| Selection | The best eligible combination by the tie order if any; otherwise the best single; otherwise "none qualifies" |
| Tie order | fewer false confirmations, then more credited positives, then more credited cross-file positives, then fewer components, then cost (cold first answer, batch of 10, peak RSS, install size) |
| Routing | None. Every arm answers every candidate. Per-stratum differences are reported as a proposal for #80, and no routing is selected from held-out results |
| Near threshold | Every one-item boundary is listed with its arm, and `near_threshold` is set: a gate of the selected arm; a contender that fails a single gate by one item; an increment equal to its minimum or one below it. At n = 20, one negative is 5 points. #80 decides with that caveat. The N2 gate is zero-tolerance and not flagged |
| Below quota | Fewer than 30 positives or 20 negatives after adjudication: inconclusive, and **nothing is selected** |
| H5 | Inconclusive when there are no intra-function positives, or the best engine credits none |
| None qualifies | Dataflow confirmation for TS is declared *partial* or *unsupported*. No own engine is built (decision 0003 rule 3). #80 decides |

**E2 selection.**
- **Coverage first** (section 4.2): below 0.80 a class is *inconclusive (incomplete labelling)*; below 1.0 its result is *provisional*.
- A class qualifies for a combination at P ≥ 0.90 and R ≥ 0.80 with at least 20 eligible gold facts. With fewer, it is *insufficient* and provisional until M0. Exactly 19 or 20 gold facts is a sufficiency boundary, listed like any other near-threshold boundary.
- Let U be the classes that qualify under any combination. Select the first combination in cost order that qualifies every class in U. If none does, select the one qualifying the most classes in U, with cost order breaking ties.
- A class in U that the selected combination misses is reported as "achievable only with ..." for #80.
- A class outside U is *partial*, with named gaps.
- Three or more partial classes send the structural route back to #80.
- The type-dependent subsets explain gains and never select. Near-threshold flags apply as in E1.

**Independence at scoring.**
- The primary result uses the frozen labels.
- Omissions are adjudicated blind: arm facts and confirmations absent from the ground truth, pooled from every arm and shuffled, without arm names. The result is a **sensitivity** analysis.
- If the sensitivity result changes a winner, #80 gets "inconclusive" with both results.

**Identity.** If H10 fails, #80 amends the identity before the knowledge model is implemented. No further experiment follows.

## 9. What each method establishes

**Unconditional ceiling.** This carries into #80 even at a measured FCR of 0.
- A qualifying result supports one claim only: *a possible static flow under the named engine, version, assumptions and recorded coverage*.
- Agreement between arms (K-and) records two model results; it is not verification.
- Concatenation (K-stitch) also depends on the accuracy of the call edges and the argument-to-parameter mapping.
- None of these establishes an unchanged value in a feasible execution. A miss never establishes absence.

The table is filled from the results. The hypotheses are entered now. A measured cell replaces its hypothesis and names its source file.

| Method | Establishes (hypothesis) | Does not establish | Limits to measure | Measured |
|---|---|---|---|---|
| Joern template, default semantics | A path under Joern's model, within the recorded depth, path limit and files | Unchanged value; feasibility; other paths | pass-through of unmodelled calls; >4,000-definition skip; default excludes; no end position | |
| Joern template plus pack | As above, under AppIntel-maintained semantics | That the pack covers libraries outside it | pack staleness | |
| Opengrep interfile rule | A trace from code matching the source pattern to code matching the sink pattern, interfile within the recorded depth | Anchoring beyond the post-filter | pattern anchoring; interfile maturity (since v2.0.0, 2026-11-13) | |
| K-and | Two engines' model results agree | Anything beyond each engine's ceiling | correlated blind spots | |
| K-or | At least one engine's model result | As for the engine that answered | the weaker engine's false confirmations | |
| K-stitch | Engine-confirmed segments joined at resolved call edges | That the joined call edge and argument mapping are right at run time | edge accuracy; positional mapping | |
| Def-use control | A local binding reaches an argument inside one function | Anything across functions; transformations | | |
| tree-sitter query | A syntactic pattern at a location | That a name binds to a given definition | no binding | |
| Oxc semantic | A reference binds to a declaration; a module record exports a name | Types; dynamic dispatch | | |
| oxc_resolver | A specifier resolves to a file under tsconfig and package metadata, without `node_modules` | External packages | `extends` into `node_modules` | |
| TypeScript checker without `node_modules` | The inferred type, with external types as `any` | Types from external or generated code | Prisma client types absent | |
| HTTP matcher | A client call and a route share method and path template | That the deployed client calls that deployment | base URL; this system only | |

## 10. Independent review checkpoints

The reviewer is **Codex** (a different model family). If Codex is unavailable, a fresh Claude agent that wrote none of the code reviews instead. The record names which one reviewed.

1. **R0, protocol and scorer**, before labelling. The first review returned 12 corrections and the re-review 13 findings (section 15). A last check of items 7, 8, 13 and 6 precedes labelling.
2. **R1, ground-truth freeze**, before any release:
   - the validator reports zero failures;
   - the adjudication log is complete;
   - the manifest is committed and tagged.
3. **R2, harness and scorer code**, before the **first held-out execution**:
   - Codex reviews the arms' harness, the frozen methods and the scorer against section 7. A passing review is recorded in `freeze/<exp>-r2.json` for the exact frozen tree hash, and the release gate checks that record;
   - Codex sees a real O1 tuning trace;
   - the release gate re-runs the fixtures. There are 77 now, covering:
     - every release refusal, and an E2 release that leaves E1 sealed;
     - completion, the shrink rule and the call-edge populations;
     - attribute disagreements, roster and escalation, draw conflicts;
     - pair wire identity;
     - drift, false stitch, duplicate and same-line predictions, renamed imports, unresolved keys, hash paths and unparsed files;
     - near-threshold boundaries, below quota, N2 untested, and two full covers of different cost;
   - the freeze tags are checked to predate every release record.
4. **R3, raw results**, before the results document is accepted:
   - every headline number is recomputed from `raw/`;
   - every false confirmation, and 5 random credited positives per arm, is checked against the code;
   - every conclusion cites its raw file.

## 11. Stopping conditions and time-box

| Step | Budget |
|---|---|
| R0 re-review | 0.5 day |
| Labelling, cross-check, adjudication, draw and freeze | ≤ 2 days |
| E2: arms, spike, tuning, freeze, R2, release, run, score | ≤ 2 days |
| E1: pre-run checks, J1 and O1 tuning (≤ 1 day each, in parallel), C0, freeze, R2, release, run, score | ≤ 3 days, in parallel with E2 |
| R3 and the results document | 0.5 day |

**Total: about 6 working days elapsed.** The first protocol implied 5.

- **Stop an arm** when it:
  - needs network access, needs to execute project code, or carries an incompatible licence;
  - fails its pre-run check;
  - exceeds half a day of setup beyond plan.
- **Stop an experiment** once its decision table can be applied. There is no tuning after release. A fix made after release is post hoc.
- **At the time-box:** whatever has not run is reported as not run, and its questions as inconclusive. An inconclusive result for an under-represented capability is an accepted outcome (owner, 2026-12-10).
- Questions that come up go to section 15 or #80 and are not chased.

## 12. Threats to validity

- **Labelling.**
  - The two families may share blind spots, and agreement is not correctness. Provenance is reported per item.
  - Natural negatives may be easier than real ones.
- **E1 measures confirmation, not discovery.** Candidates come from ground truth, and real discovery is noisier.
- **Small numbers.** At n = 20, a 2/20 FCR is compatible with about 30% at 95% confidence. Hence the near-threshold rule.
- **Stitch and cross-component** results rest on one system.
- **Corpus.**
  - Two repositories have few stars and may be partly AI-written.
  - The gaps in section 3 limit what can be claimed.
  - The sample covers 8% to 22% of each repository's scope.
- **Leakage** is controlled by process and the release gate, not enforced by the operating system. The manifest makes a changed answer detectable, not a peek.
- **Amendment A2 was defined after inspecting held-out code.** Arm builders therefore know that the held-out storefront uses declarative API clients and that Express flows run through service modules. Mitigations:
  - the client-call definition is stated generically (declarative API clients: RTK Query, tRPC client calls and similar);
  - arms must implement it generically, and the identifier guard (decision 0010 rule 3) rejects repository identifiers;
  - H11 and every cross-component result is reported with this caveat.
- **Validity limits.**
  - Results hold for the pinned versions only.
  - Opengrep interfile is four weeks old [V: release dates].
  - Latency comes from one Mac.
  - Running without `node_modules` is the threat model's constraint, so checker results understate what a full install would give.

## 13. Outputs and raw-results layout

Everything is under `prototypes/static-analysis/` (README there).
- **Built now:** `corpus.json`, `kit/`, `labelling/`, `config/` and `scorer/` with `scorer/tests/`.
- **Added in the run phase:** `arms/e1/`, `arms/e2/`, `methods/e1/` (segment generator, HTTP matcher), `methods/e2/` (E2 merge), `freeze/` (per-experiment freeze records, R2 sign-offs, release log), `raw/<arm>/<repo>/` (every path, node counts, manifests, logs, process-tree RSS) and `results/` (written only by the scorer).
- **Ground truth** is committed after scoring.
- **Conclusions** go to `docs/prototypes/static-analysis-e1-e2-results.md`, with the filled section 9 table.

## 14. Cost

- No Anthropic API credits.
- Labelling runs on the Codex and Antigravity subscriptions through their official CLIs (decision 0012). Arms and adjudication run on subscription Claude Code. Everything else is local compute.
- Owner time goes only to unresolved disagreements and the decision in #80.

## 15. Answers, departures and review changes

**Owner answers (2026-12-10):**
- The adjudicator is a separate Claude Code session, under the leakage rule.
- Process separation is enough; there is no encryption.
- No sixth repository: Pages Router is out of scope (decision 0014), and the server-action HOF stays a recorded gap.
- Three held-out and two tuning repositories.
- Codex is the reviewer at R0, R2 and R3.

**Departures from the commissioning brief, accepted by the owner:**
- three held-out repositories;
- C6 plus the conditional C7 instead of "tsgo";
- the coverage gaps;
- ground truth outside the repository, with a hash manifest;
- K-stitch limited to concatenation;
- Opengrep anchoring marked as an assumption;
- a longer document.

**Codex review R0 (2026-12-10), all 12 corrections accepted by the owner and applied:**
1. Exact label units with a coordinate convention, tracked field, allowed transformation, forbidden spans, required crossings, alternative paths, an action-parameter kind, code-backed negatives, and unresolved items excluded and counted (sections 4.4 and 7).
2. One anchored answer per arm for both recall and FCR. Drift and pre-filter hits are diagnostics with k/n. Explicit unknown outcomes. FCR scoped to selected negatives (section 7).
3. A frozen decision table with named baselines, ties, a combination without a qualifying single, no routing, pooled point estimates, the H1 band, and near-threshold reporting (sections 2 and 8).
4. A label-blind segment generator on pinned E2 edges, and pair precision and recall with false joins, scoped to one system (sections 5 and 7).
5. Frozen deployable combinations with hosts, merge rules and a cost order. Per-class scoring of what each combination emits. Type share never selects (sections 6 and 8).
6. A release gate after the freeze, frozen labels as primary, blind pooled omissions as sensitivity, and R2 before the first held-out execution (sections 4.1, 8 and 10).
7. A bounded sample, a frozen allocation with counting rules, provisional strata, and softened screening wording (sections 3, 4.2 and 4.5).
8. Units, keys and one-to-one matching per class, with applicability rules and fixtures (sections 6 and 7).
9. A parse manifest, per-candidate outcomes, a 90% evaluable minimum, and a cost protocol with process-tree RSS used only after accuracy (sections 7 and 8).
10. C0 pinned with defined semantics and compared on intra-function candidates; the redundant gate dropped; J1 and O1 tuned equally; an O1 trace fixture (section 5).
11. The unconditional evidence ceiling, including combinations (section 9).
12. Identity checked on raw spans, with overloads and merging defined (section 7).

**Simplifications made while applying them:**
- **No routing.** Rather than define a routed combination, no routing is selected in this experiment.
- **Edge classes on a 10-file subset.** Call edges and imports are labelled on a 10-file subset per repository instead of the full sample.
- **Negatives stay at 20.** A 30-negative bucket is drawn only if labelling time allows.
- **Methods written with the arms.** The segment generator, HTTP matcher and E2 merge are specified here and written with the arms, not now.
- **Sample not drawn yet.** It is drawn at labelling start, because nothing beyond fetching and pinning runs against the corpus before the re-review.
- **Increments as item counts.** They are expressed as item counts rather than percentage points, so they stay meaningful at these sample sizes.

**Codex re-review (2026-12-10): ready after corrections, all applied.** The owner accepted the deferrals above as justified.

Blockers before labelling:
- **7.** Completion records with explicit zeroes; a frozen deadline rule (coverage below 0.80 is inconclusive, below 1.0 provisional); predictions in unfinished files never charged; a timed tuning batch, then a frozen shrink rule by stratified rank (section 4.2).
- **8.** The gated call-edge population is cross-file only. Same-file and external calls are labelled and scored separately, enforced by `edge_scope` in validation and scoring. The twice-mounted router fixture now predicts one mount twice (sections 6 and 7).
- **13.** Agreement compares decision-bearing attributes. A persisted audit roster requires a decision for every id. Conflicting E1 proposals are reconciled before the draw (section 4.3).
- **4.** The H11 roster is defined and includes every pair's client call. Pairs carry route identity and wire field, enforced by the schema, the draw and the scorer, with a mismatched-field fixture (sections 4.4 and 7).

Before release:
- **6.** Per-experiment release by the runner, from a tuning-only builder workspace; tagged freeze records; a recorded R2 sign-off; refusal when `arms/<exp>/` or `methods/<exp>/` is missing; only that experiment's inputs released; the experiment id and E2 edge hash logged; fixture tests of every refusal (sections 4.1 and 10).
- **3.** Nothing is selected below quota. Boundaries are listed for selected arms, one-item contenders and increments (section 8).
- **5.** The 19/20 sufficiency boundary, and a fixture with two full covers of different cost (section 8).
- **9.** The manifest is required. Gold in unparsed files stays as misses. N2 evaluability is reported, and below 0.75 the hashing gate is untested (sections 7 and 8).

Minor:
- **1 and 2.** Fixtures for the sink check, a satisfied crossing, and refused duplicate candidate rows.
- **10.** C0 is tagged before tuning; the O1 depth is recorded; a real O1 trace is shown at R2; H5 is inconclusive without a usable denominator.
- **12.** Identity results name the held-out filter and the emitting arm.
- **11.** Already closed.

**Codex final check (2026-12-10).** Item 8 was closed; the rest are now closed too.
- **7.** Two timed workloads (edge-labelled and ordinary tuning files), and a shrink estimate that uses their fixed counts per repository. The floor of 15 is kept (section 4.2).
- **13.** A batch without its seeded roster, or with a trimmed one, is refused. Same-span proposals that differ in transformations or crossings are adjudicated, not collapsed by ID (section 4.3).
- **4.** Pair client calls outside the sample are flagged roster-only. The scorer admits them only for drawn pairs (section 4.4).
- **6.** E1's edge input must match the hash pinned after E2's release. Candidate lists carry no half or item marker (sections 4.1 and 4.3).
- **Fixtures:** 76 pass; 77 with the ingest fixture added when labelling started.

**Amendment A1 (2026-12-10, owner decision, before any freeze and before any arm output exists): labelling families after the Gemini quota ran out.**

*Trigger.* About 70 minutes into labelling, Antigravity returned HTTP 429. The Gemini five-hour limit reached 0%, and only 42% of the weekly limit remained. The remaining Antigravity work needs roughly 2.6 weekly quotas. Dense held-out files are also heavier than the timed batch suggested (one router file took 8.5 minutes and produced 108 labels).

1. **Tuning repositories** (codu, sea-notes): Codex labels them alone. Claude adjudicates a seeded 20% audit sample.
   - Ground-truth completion for these repositories needs only Codex.
   - Their labels carry provenance `single-family-*`, and `ground-truth.provenance.json` marks them single-family.
   - They serve tuning only and never feed a decision metric. Decision metrics use only the held-out repositories in any case (section 8).
2. **Held-out repositories** (skateshop, ecommerce-platform, chadnext): two families are kept. Codex is the first. The second is chosen in this order:
   - **(a) Gemini on a lower tier**, pinned and recorded. It is re-timed on 2 held-out files once the five-hour window resets, then projected against the remaining weekly quota. Gemini is spent only on held-out facts and the flow cross-check.
   - **(b) A fresh Claude Code session**, for the held-out remainder that (a) cannot cover before the deadline. This is acceptable here because the systems under test are deterministic engines, not Claude: decision 0009's bar on Claude labels protects the evaluation of a Claude-based system, and E1/E2 is not one.
     - It never builds, tunes or sees arms, and it is not the adjudicator session.
     - It runs sequentially on the owner's subscription, which E5 also uses, and its usage is logged.
   - Every label records its labeller. `ground-truth.provenance.json` records which family labelled each held-out file.
3. **Flows.**
   - Codex's proposals stand.
   - On held-out repositories, the second family does the blind cross-check, and proposes independently only if quota allows. Otherwise the cross-check suffices, with disagreements adjudicated.
   - Tuning flows are single-family, with a 20% audit.
4. **Deadline.** The deadline stands. Held-out classes still incomplete at the deadline follow the frozen rule (section 4.2): provisional or inconclusive.

**Amendment A2 (2026-12-10, owner decision, before any freeze and before any arm output exists): two E1 definitions corrected after the held-out labelling of ecommerce-platform began.**

*Trigger.* Codex's proposals found no P5 flows and one cross-component pair. Inspection showed why:
- `tsyringe` is unused (the corpus description was wrong, and is corrected in section 3);
- the storefront calls its API through about 30 RTK Query endpoint definitions and only one direct axios call.

Under the old definitions, P5 (6 of the 30 held-out positives) and the cross-component quota could not be filled.

1. **P5** becomes "Express handler → separate service or repository module → Prisma (cross-file)". Dependency injection is no longer required. Matching items Codex filed under P6 are re-stratified by the adjudicator.
2. **Declarative API clients count as client calls.** An endpoint defined through one is an `outbound_call`:
   - **RTK Query:** unit is the endpoint's `url` value; `client: fetch`, `package: @reduxjs/toolkit`, `operation: rtk-query`; attributes `method`, `url_template` and `target_route`. The client half of a pair ends at the endpoint's `body` property.
   - **tRPC client calls:** `package: @trpc/client`, `operation: trpc`.
   - **Similar clients** follow the same form.

   The scorer, the HTTP matcher and the roster filter are unchanged, because the client stays `fetch`.
3. **Consequences.**
   - ecom's fact labelling and flow proposals were paused while this was decided, then resumed under A2.
   - A supplementary Codex proposal round (`supp2`) covers X and P5.
   - The threat to validity is recorded in section 12.
   - *Limitation:* codu, a tuning repository, was partly fact-labelled before A2, so its tRPC client calls may be missing from the earlier files. This affects tuning only.

## Stopped (2026-12-10, decision 0015)

[Decision 0015](../decisions/0015-provisional-stack-and-build-first.md) stopped E1 and E2 after tuning on codu and sea-notes. Neither experiment ran on held-out code. Tuning labels were final, ecommerce-platform and chadnext were labelled by two families and cross-checked, and skateshop was labelled by one family. No held-out labels were adjudicated or frozen. No R2 or R3 review was done.

- **E1:** Opengrep credited 2 of 12 positives with 0 of 10 false confirmations and all 22 candidates evaluable (55 s cold, 2.1 GB peak). Joern credited 2 of 12 with 3 of 8 false confirmations and 19 evaluable (15 s cold, 1.2 GB peak). K-stitch on Joern credited 5 of 12 (4 of 11 cross-file) with 2 of 6 false confirmations. The def-use control credited 1 of 12 with 2 of 10 false confirmations. See the [raw tuning results](../../prototypes/static-analysis/results/tuning/).
- **E2:** On 576 tuning facts, Oxc alone reached 100% precision except for outbound calls (17/20, with three probable label gaps) and 93–100% recall (56/60 cross-file call edges and 117/121 ORM sites). Tree-sitter was close. TX gained four ORM sites and the TypeScript 6 checker filled 42 of 4,753 fields, gaining three cross-file edges. The TypeScript 7.1 RC spike used its native API from Go without Node. See the [tuning outputs and spike](../../prototypes/static-analysis/results/).
