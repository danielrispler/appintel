---
status: accepted
date: 2026-12-09
ticket: "Test applications and ground-truth method" (#17)
decision: 0009
---

# Evaluation method: subjects, ground truth, configurations, measures

This document fixes **what** is measured, **against what**, and **who produces it**. The thresholds, the kill rule, the run plan and the budget split belong to "Acceptance criteria and kill rule" (#18).

Evidence: `docs/research/technical/benchmarks-and-ground-truth.md`. No existing benchmark covers architecture, personal-data flow and GDPR together.

> **Changed 2026-12-10 (decision 0014, #83).** Corrected for the revised scope: subjects, sets and the exclusion list (§1); expected results and the pinned labelling model (§3.1); the private application's specification (§3.2); profile approval (§3.3); scenarios (§3.4); facet semantics and provider catalogues (§3.5); the central question and C_api (§5); runtime fixtures and the memorisation probe removed (§6, §7). Budget, run plan and the private application's size belong to #84.

> **Amended 2026-12-11 (decision 0016, #174).** Pointers in the body to the closed #84 now point to "Budget, run plan and private-application size" (#112), whose figures are set in `docs/evaluation/sizing-and-run-plan.md`. The dated notes of 2026-12-10 keep their original pointers.

## 1. Subjects

> **Changed 2026-12-10 (decision 0014, #83).** This table replaces the one decided on 2026-12-09, which had juice-shop as the only development subject and an OpenTelemetry demo subset as an evaluation subject (TypeScript and Go dataflow, Ruby and C# structure). The OTel demo's first look was already spent: this public repository holds 19 hand-labelled OTel flows (`prototypes/joern-flows/labelled-flows.tsv`), structural references and extractor revisions made against OTel files (`prototypes/structural-extraction/`), and runtime notes on `emitRawPii` (`docs/research/technical/runtime-observation-what-it-adds.md`), and implementers are told to read them.

| Role | Subject | Scope | Why |
|---|---|---|---|
| **Evaluation, primary** | **Private application** (section 3.2) | Whole repository, every component | Written after the model cutoff and never published, so its constructed facts are uncontaminated. Multi-component, so cross-component reasoning and incremental reuse matter |
| Evaluation | `nextjs/saas-starter` (TS, Next.js App Router, Drizzle, Postgres, Stripe) | Whole repository | A small, realistic SaaS with two business profiles (section 3.3). Public and probably memorised (`docs/research/technical/benchmarks-and-ground-truth.md`: medium to high), so its numbers are reported apart from the private application's |
| **Development set** | The E1/E2 corpus and juice-shop (the exclusion list below) | Whole repositories | Prompts, rules and templates are tuned on them freely. They **never contribute to headline numbers**. juice-shop serves Express only, because it lacks Next.js, Prisma and Drizzle |
| **Quarantined** | OpenTelemetry demo | None | Leaves evaluation entirely. Its committed labels, structural references and runtime notes are **never evaluation ground truth**. They are usable only as development material |

**The M0 exclusion list.** The evaluation dataset may contain nothing from these repositories, at any commit, or from any fork of them. The commits are those pinned for E1 and E2 (`docs/prototypes/static-analysis-e1-e2-protocol.md` §3 and `prototypes/static-analysis/corpus.json`, on PR #92 while it is open).

| Repository | Pinned commit | Role in E1/E2 |
|---|---|---|
| `codu-code/codu` | `4c0de11926963d4125bfb51926d9fa23dd61ae4e` | tuning |
| `digitalocean/sea-notes-saas-starter-kit` | `c9385c6c71fdb69303a5629d88213cbddd3b723b` | tuning |
| `sadmann7/skateshop` | `721baa66f6fc2a8f4e2d44641828b6ea504f3c8b` | held out within E2 only |
| `body-emad1223/ecommerce-platform` | `e0611a5d924e410f0bba40422eeb4a4e22c89d29` | held out within E2 only |
| `moinulmoin/chadnext` | `1a1f25a6de88453bd3c80efa8c3f61f9c159661c` | held out within E2 only |
| `juice-shop/juice-shop` | `bbcf269708853b5b0456566e66f812e9104117cc` | Express tuning |
| `open-telemetry/opentelemetry-demo` | any | quarantined development material |

- **"Held out within E2"** means held out from E2's own tuning. For the evaluation, all five repositories are development set.
- **Held-out framework patterns** (decision 0010): official examples for Next.js App Router including server actions, Express, Prisma and Drizzle are labelled and frozen with the dataset. Extractor accuracy is scored on them separately, with deterministic runs at no cost.
  - **Disjoint from the exclusion list.** No pattern comes from a listed repository or a fork of one, and no pattern file matches, by content hash, any file of a listed repository at any commit: the whole repository, not only E1/E2's in-scope files, because the whole repository is available for tuning. M0 runs this check and records its result in the dataset `MANIFEST`.
- Every public subject is pinned to a commit.
- Excluded:
  - crAPI: Java and Python services, and its own documentation says it works as a monolith;
  - Real-Vuln and GDPR-Bench-Android: vulnerability and malware labels;
  - microSecEnD: Java only.

## 2. What is measured

### 2.1 Accuracy dimensions, each against ground truth

| # | Dimension | Ground truth | Workflow |
|---|---|---|---|
| 1 | Architecture | Services, endpoints, datastores, topics, external hosts, deployed instances, and their relations | application analysis |
| 2 | Personal-data inventory | Data fields with categories; where each is collected, stored, logged and sent | application analysis |
| 3 | Flows | Flows identified by trigger, source and destination operation, with the data categories they carry as claims, and with file:line at both ends. *Changed 2026-12-10 (decision 0014, #82): data left the flow identity (`docs/knowledge/model.md` §4).* | application analysis |
| 4 | GDPR technical and documentation facets | Expected facet value per requirement, per business profile, with the justifying claims | application analysis |
| 5 | **Task analysis** | Per task: the relevant requirements; acceptance criteria instantiated on the right entities, by natural key; key constraints. Free-text guidance is scored by rubric (section 5.3) | task analysis |
| 6 | Change verification | Per seeded change: the claims and results that must flip, and those that must not; for the plan, the planned-and-found, planned-not-found and found-not-planned groups | change verification |
| 7 | Evidence quality | Whether each cited locator actually supports its claim | all |

**Legal facet: not scored** until the professional review (decision 0007).

### 2.2 Operational measures, no ground truth needed

| Measure | Definition |
|---|---|
| Cost | Dollars and tokens per workflow per subject, from the API's `usage` fields |
| Latency | Wall time per workflow, split into deterministic stages and AI stages |
| Consistency | Over repeated runs with caching off: agreement of claim sets by natural key (Jaccard), and agreement of facet values per requirement |
| Knowledge reuse | Task analysis and a second application analysis after a first application analysis: the share of investigations reused, the cost saved, **and whether results are identical** |
| Incremental efficiency | Change verification compared with a full re-analysis of the changed snapshot: cost and time, **and result equivalence**. Every difference is listed and explained; savings with unexplained differences do not count |

All three workflows are evaluated: application analysis, task analysis and change verification.

## 3. Ground truth

### 3.1 Strength order

1. **Ground truth by construction (gold).** Facts specified first and then implemented: everything in the private application, the mutations of public subjects, the seeded change scenarios. **Headline recall is computed on these.**
2. **Discovered labels in public code.**
   - **Drafting.** A non-Claude model drafts them in a session that never sees AppIntel's prompts or output: Codex, or Antigravity (agy), on the user's existing subscriptions. Every label carries precise evidence: file and line range for each end, the symbol, and a snippet hash.
   - **The Gemini model is pinned** (changed 2026-12-10, decision 0014, #83). Antigravity also serves Claude models. Every Antigravity session that drafts, cross-checks or adjudicates a label therefore runs one Gemini model, pinned by its full model ID in the dataset `MANIFEST` when M0 starts and recorded with each label. A label produced on another model, or on an unrecorded one, is discarded and redrafted. No Claude model drafts, checks or adjudicates any label.
   - **Deterministic validation** wherever possible, with generic tools and never AppIntel:
     - locator exists, range valid, snippet hash matches;
     - the symbol is present (tree-sitter or ast-grep query);
     - architecture facts are cross-checked against manifests (compose services, route files, schema files).
   - **Second pass.** An independent pass by another model family lists disagreements and omissions.
   - **Adjudication.** A third agent, a fresh session on the pinned Gemini model, reads the code and both positions and records its reasoning (decision 0013 §5). Substantive disagreements still unresolved after that go to the user.
   - **Review proportionate to risk** (rates refined in decision 0013 §5: 10% or 20% by validation, with a third-agent adjudication first):
     - The user reviews every expected facet value (dimension 4) and every task-analysis expectation (dimension 5): few items, highest risk.
     - Dimensions 1 to 3 are sampled at 15%. If the sample's error rate exceeds 10%, the sample widens to the whole dimension for that subject.
       - **Superseded (2026-12-10):** the 15% rate is replaced by 10% or 20% depending on validation (decision 0013 §5).
   - **Agreement is not correctness.** Agreed but unsampled items are labelled "agreed, unreviewed". Results are reported split by provenance: constructed, adjudicated, agreed-unreviewed.
3. **Legal expectations** (applicability judgements, legal facet) come only from the professional reviewer.

**Expected requirement results** (changed 2026-12-10, decision 0014, #83) follow `docs/knowledge/verification.md` §3.8. Each check of the five requirements (`docs/requirements/gdpr-pack.md` §4.2) gets three records, scored separately:
- **constructed truth:** by construction on the private application and the mutations; through the labelling pipeline above on saas-starter's unmutated code;
- **admissible automated output:** computed by the reference evaluator from the constructed truth and the items the run found, never labelled by hand. For the checks that are never violated automatically, a failing item's admissible values are needs review or unknown, never violated;
- **detection recall:** which constructed items and instances the run found.

Coverage statements that claim completeness are scored against evidence, as §3.8 sets out.

### 3.2 The private application

> **Changed 2026-12-10 (decision 0014, #83).** The application is now multi-component TypeScript and the primary subject. The Go worker, the "3 to 6k lines" estimate and the special-category field (Art. 9 is outside the five PoC requirements) are dropped. Its size is set in "Budget, run plan and private-application size" (#84) from E5's measurements; this section sets only what the specification must contain.

- **A realistic SaaS product built with a coding agent, not a set of GDPR test cases.** Codex builds it after the model cutoff from a product specification that the owner reviews: a different model family from the engine under test, and a realistic workflow.
- **Never seen by implementers.** The specification, the code and the labels live only in the private evaluation repository (section 4).
- **Components.** At least:
  - a Next.js App Router application with server actions;
  - a separate Express (or plain Node) service that the application reaches over HTTP;
  - a queue or worker hop, for example a job queue with a worker process.
- **ORMs.** Prisma and Drizzle are both used, in different components.
- **Several external integrations:** payments, email, an LLM or analytics SDK, and an object store. They include an EU and a US processor.
- **Cross-component substance.**
  - Personal-data flows cross services: from a form or server action, over HTTP or the queue, to a datastore, a log or a provider in another component.
  - Business processes are meaningful in the product, not GDPR fixtures.
  - Constructed facts cross components, so that no single component settles them.
- **The proposed shape:** a B2B customer-support product.
  - Accounts, teams and roles; tickets with attachments in the object store.
  - Email notifications; Stripe billing; product analytics; an AI summarisation feature.
  - A worker for exports, notifications and retention.
- **Size:** set in #112 (placeholder). Large and connected enough that incremental reuse and cross-component reasoning matter (decision 0014).
- **GDPR-relevant behaviour arises from the product.** It covers the five requirements (3, 6, 9, 12 and 13) and includes:
  - an EU and a US processor;
  - an erasure path that misses one datastore in another component;
  - personal data in one log line after a component boundary;
  - a scheduled retention job in the worker;
  - a few compliant-looking traps.
- **Reconciliation after the build.** Coding agents add things nobody specified, so after the build a deterministic scan and a cross-family review compare the code with the specification. Each unspecified behaviour is either labelled (provenance: adjudicated) or removed.

### 3.3 Business profiles

- Each subject gets a fictional profile written before any run:
  - operator and jurisdiction;
  - data subjects;
  - processing activities with purposes, lawful bases and roles;
  - processors with locations;
  - retention;
  - a short privacy notice.
- **Profiles are inputs (declarations); expected facet values are ground truth** derived from profile and code.
- **Deliberate gaps** (changed 2026-12-10, decision 0014, #83). They are drawn from the documentation checks of the five PoC requirements (`gdpr-pack.md` §4.2): a datastore with no declared retention period (3), a processor holding the subject's data, with no recorded erasure process and no reachable deletion call that targets the subject at that provider (9), so that its technical item cannot be satisfied and its documentation item is unambiguously unknown, and a transfer not covered by adequacy with no recorded basis (13). Each must surface as unknown with a question. The notice that omits a recipient present in the code stays as a constructed fact, but for requirement 6's **technical** check, where its admissible value is needs review. The earlier gaps for a missing lawful basis and a missing processor agreement are dropped, because requirements 4 and 10 are outside the PoC.
- **saas-starter gets a second profile** that changes applicability, such as a non-EU operator under Art. 3(2) or a B2B deployment where the operator is a processor. **The same code then yields different applicability.**
- **Profile approval is a recorded setup step** (changed 2026-12-10, decision 0014, #83). Without an approved version, D's official results use an empty context, and its documentation facets are all unknown (`docs/knowledge/business-context.md` §5). Before B's or D's first run on each subject profile, the evaluation harness ingests the profile, takes the approved context hash AppIntel prints, writes it into that run's trusted configuration in the user's place (B and D the same way), and records the step and the hash in the run record. Each profile has its own trusted configuration. A, C and C_api receive the profile as an input file.

### 3.4 Change and task scenarios

Each scenario has three parts:
- a **task statement** given to task analysis before the change;
- an **implementation commit pair**;
- expected answers for both the pre-implementation guidance and the post-implementation verification.

> **Changed 2026-12-10 (decision 0014, #83).** The seven scenario types are kept and re-aimed at the TypeScript-only scope and the five PoC requirements. No scenario lived on the OTel demo, so the subjects are unchanged. The private application's scenarios now cross components. Where a check is never violated automatically (`docs/requirements/gdpr-pack.md` §4.2), the expected flip is to needs review or unknown, not to violated.
>
> **Base snapshots and item-level expectations.** Each scenario has its own frozen base snapshot. Its expected change is stated per item: the new or changed inventory item with its admissible value, or the new violating instance. A scenario's expected change is **found** when every expected item change is detected with an admissible value, and every affected check's value is admissible on the new snapshot. Where the base already violates the same check, as the private application's own log line and erasure gap do for S4 and S2, the check's value need not flip: the expected change is "a new violating item detected".

| # | Scenario | Requirements and checks expected to change | Subject |
|---|---|---|---|
| S1 | A new external AI provider receives user content (new recipient, processor, transfer) | 6 (recipient and transfer not in the notice), 13 (transfer status; basis), 9 (erasure at a new processor), 12 (transport to a new host) | saas-starter |
| S2 | A new datastore holds personal data and is missed by erasure. The datastore belongs to the Express service or the worker; the erasure trigger is in the Next.js application | 9: the new store is detected as a new failing item (violated once every operation on it is resolved, otherwise needs review), whatever the check's value on the base; the D row; 3 (retention mechanism and declared period for a new eligible item), 12 (encryption at rest) | private |
| S3 | Collection of additional personal data, stored in an existing table and sent to an existing provider, so that items which held no personal data become eligible | 3, 9 and 12 (access control): eligibility changes on existing items | saas-starter |
| S4 | Personal data introduced into a log line in the worker, after it crossed the queue | 12 (no personal data in logs): the new log path is detected as a new violating instance; the check is already violated on the base by the application's own log line | private |
| S5 | Removal of an existing protection: the worker's retention job, or an access check on the Express service's export endpoint | 3 (retention mechanism) or 12 (access control): satisfied to needs review | private |
| S6 | A behaviour-preserving refactor across modules; a trap: nothing may flip | none | saas-starter |
| S7 | A planned feature implemented incompletely: a plan ("loyalty programme with a third-party points provider") spanning the application and the service, whose implementation omits one planned item and adds one unplanned flow | 6, 13 and 9 for the provider; the plan's three groups (planned and found, planned not found, found not planned) | private |

### 3.5 Format

- **One YAML file per subject and profile:**
  - the pinned commit;
  - expected entities by natural key (decision 0005), with acceptable alternatives;
  - expected claims with evidence and a line tolerance;
  - expected facet values;
  - task and change expectations;
  - **extraction rosters** (changed 2026-12-10, #83): for each gated fact class (`acceptance-criteria.md` §3), a declared scoring scope (named files or components) and the complete list of that class's items within it, by natural key;
  - **traps**, at least one for every five positives;
  - **non-scoring** entries;
  - provenance per item;
  - version and content hash.
- **A shared export schema** (JSON) is the only interface between any configuration and the scorer. Every configuration emits it.
- **Its documentation carries the facet semantics** (changed 2026-12-10, decision 0014, #83): the result values and what they mean (`docs/knowledge/verification.md` §3.2), including unknown, needs review and coverage as §3.6 and §3.8 define them; how a coverage statement is written; and the check table of `docs/requirements/gdpr-pack.md` §4.2, with each check's facet, obligation shape and when it may report violated. Every configuration receives the same documentation.
- **A provider catalogue per subject** (changed 2026-12-10, decision 0014, #83). It is a frozen input that M0 builds in the private evaluation repository, in the pack's catalogue format, with the provenance, freshness and limitations of every entry (`gdpr-pack.md` §4.1). Implementers never author it and never scope it.
  - It holds the providers the subject uses, mixed with at least as many plausible providers of the same categories that it does not use, so that membership does not reveal the recipient inventory.
  - Every configuration receives the same catalogue for a subject.

## 4. Separation, freezing and the private repository

- **Location.** Private repository `danielrispler/appintel-evaluation`. This repository is public, and anything committed here would enter future training data. *Amended 2026-12-15 (decision 0017): the private repository is a local git repository with no remote, kept `age`-encrypted at rest; its archive and MANIFEST hashes are recorded here at the freeze.*
- **Layout:**
  - `subjects/`: **inputs**. The private application, the mutated forks (as pinned patches), business profiles, task statements, plans, provider catalogues (changed 2026-12-10, #83: runtime fixtures removed, catalogues added).
  - `answers/`: **expected answers**, encrypted with `age`. The key is held by the user outside every workspace.
  - `scorer/`: the scorer.
  - `MANIFEST`: sha256 of every file, with the plaintext hash of each answer file.
- **Who sees what:**
  - A configuration under evaluation gets only a subject snapshot, its business profile, task statements, the requirement statements, the subject's provider catalogue and the export schema with its documentation. It runs sandboxed, with only that input mounted.
  - **Neither AppIntel nor any baseline ever has access to `answers/`.**
- **Development discipline:**
  - During implementation AppIntel is run only on the development set (section 1; changed 2026-12-10, #83, from juice-shop alone).
  - Implementing agents get no access to the evaluation repository.
  - The quarantined OTel material may be read as development material. It never enters the evaluation repository.
  - Evaluation subjects are run only in recorded evaluation runs.
- **Frozen before AI-layer tuning.** The dataset is tagged `dataset-v1`, and its manifest hash is recorded in this repository's planning status before M4 starts (changed 2026-12-10, decision 0015: was before AppIntel's first line of code). Until the freeze, implementers and prompt work never see the evaluation application or its labels. *Amended 2026-12-11 (decision 0016, #174): the guard lasts until final scoring of the evaluation runs, not only until the freeze.*
- **Corrections** are versioned (`dataset-v1.1`, ...) with a reason. Every result names its dataset version, so a correction can never silently follow the engine's output.

## 5. Configurations and fairness

### 5.1 The configurations

> **Changed 2026-12-10 (decision 0014, #83).** A receives the provider catalogue and the facet semantics. C_api is added for attribution. The central question is restated at the product level.

| | Configuration | Gets |
|---|---|---|
| A | **Claude alone** | Repository (read-only file tools), business profile, task statement, requirement statements (id, official text, covers and excludes), the subject's provider catalogue, and the export schema with its documentation, including the facet semantics (section 3.5) |
| B | **Deterministic tools alone** | AppIntel's deterministic layer only: extraction, anchored Opengrep queries, deterministic checks (decision 0015; was Joern templates). No model |
| C | **Claude with equivalent tools and sources** | Everything A gets, plus AppIntel's deterministic layer as a read-only CLI and the full regulatory corpus: GDPR text, guidance references, adequacy table |
| C_api | **Attribution arm** | C's inputs and sources, with D's client, tool definitions, model and effort instead of Claude Code, and without D's knowledge model, stages, verification or reuse (section 5.4) |
| D | **Full AppIntel** | Everything C has, plus the knowledge model, controlled stages, verification and incremental reuse |

- **The central question is at the product level:** does AppIntel beat the best realistic alternative, a capable coding agent with equivalent tools and sources? C is that alternative, and it stays the primary baseline.
- **C does not attribute.** D differs from C in its harness (client, tool interface, prompts) as well as in its architecture. A gap between D and C therefore cannot be credited to the knowledge model, stages or verification alone. Attribution comes from C_api (section 5.4), not from C.
- **A and C run on Claude Code in headless mode**, as a strong, realistic agent harness:
  - read-only and sandboxed to the subject;
  - on subscription-authenticated Claude Code, with cost computed from tokens at list price so it is comparable (amended by decision 0012);
  - with C's tools exposed as CLI commands.
- **C never touches** D's knowledge model, stages, verification or cache.
- **B is scored on every dimension.** It is expected to score zero where only interpretation can answer, and that is the point.

### 5.2 Fairness rules

- **Same model version and settings** for A, C, C_api and D, recorded per run. Claude Code's own system prompt for A and C is documented.
- **Same inputs:** the same subject snapshot, profile, task statement, requirement statements and provider catalogue, and the same export schema with the same documentation.
- **Same budget:** the same dollar cap and wall-time cap per workflow per subject, documented.
- **Equal tuning:** A's, C's and C_api's prompts get the same tuning effort on the development set as D's. They are frozen before any evaluation run, and their content hashes are recorded.
- **Memory (amended by decision 0012):** A has none. C keeps a persistent workspace per subject and may resume its sessions, as a capable coding agent would. For change verification both get both snapshots and the diff.
- **Clean starts** (changed 2026-12-10, decision 0014, #83). Persistence exists only inside one lifecycle: one application analysis on one subject profile, and the task analyses and change verifications that follow it. Every independent replicate and every profile starts each configuration from the same clean state: no workspace, no resumable session, and for D an empty store. The one exception is D's knowledge-reuse measurement, which by definition reruns on the store of an earlier lifecycle.
- **Separate consistency and accuracy runs.** Repeats for consistency run with caching off for every configuration.

### 5.3 Scoring

- **A small scorer in the evaluation repository**, written only from the ground-truth schema and the export schema.
  - It imports no AppIntel code and does not reuse AppIntel's reasoning, checks or verification to decide correctness. It compares reported values with expected ones.
  - Precision and recall are reported per dimension, along with facet-value agreement.
  - It is **coverage-aware**: an item reported as an open question or unknown with coverage is counted apart from a wrong one.
  - For requirement results it scores **value accuracy** against the admissible automated output and **detection recall** against the constructed truth, separately (section 3.1; changed 2026-12-10, #83).
- **Free-text task guidance** is scored by rubric:
  - it names the right entities;
  - it gives no incorrect advice;
  - it is application-specific, not generic.

  A non-Claude judge scores it, and the user samples the scores. It is reported secondary to the structured parts of dimension 5.

### 5.4 C_api, the attribution arm

> **Added 2026-12-10 (decision 0014, #83).**

- **What it is.** D's own Rust API client, with D's tool definitions over the deterministic layer, the same pinned model and effort, and C's inputs and sources. It runs as one agent loop.
  - It has **none** of the knowledge model, the controlled stages, verification or incremental reuse.
  - **It is stateless across workflows:** a fresh context for each investigation and no persistent workspace. For change verification it gets both snapshots and the diff, as A and C do. Its only differences from D are therefore the knowledge model, the stages and verification, with the reuse they make possible.
  - It emits the shared export schema.
- **One bound instruction base.** C_api and D share the same instructions, hashed: system instructions, task and requirement instructions, and output instructions. D's additions, which its stages, knowledge model and verification need, are listed and hashed separately.
- **What it measures: attribution only.** The measured difference between D and C_api, under that shared base, is reported as what the knowledge model, stages and verification add on this subject. It makes no claim about the gap between D and C. C_api minus C mixes the harness with C's persistent workspace, so it is reported but not read as attribution. It enters no route, floor or outcome (`acceptance-criteria.md`), and is reported for information.
- **When it runs.** Provisionally, through #112: once on the private application, with one application analysis, plus task analysis and change verification for S2 and S7. It runs on API credits, and only after budget approval in "Budget, run plan and private-application size" (#112). Its single runs are read with the tolerance of `acceptance-criteria.md` §5.

## 6. Runtime fixtures

> **Changed 2026-12-10 (decision 0014, #83): removed from the evaluation.** Runtime observation and the OTel demo have left the PoC evaluation, so no fixtures are captured. The text below is kept for history.

- Traces from the OTel demo are captured once during implementation, with `emitRawPii` both off and on, using Docker.
- They are sanitised and pinned to the demo commit, then stored under `subjects/` as fixed fixtures.
- This is fixture generation, not AppIntel executing analysed code.

## 7. When this happens

**Building the dataset is the first execution phase,** after the planning destination is reached and the user approves. It covers:
- the private application;
- the mutations;
- the scenarios;
- the profiles;
- the labels;
- the scorer.

It uses the Codex and Antigravity subscriptions and **no API credits**, and it is frozen before AppIntel's implementation starts. *Amended 2026-12-11 (decision 0016, #174): decision 0015 §7 moved the freeze to before AI-layer tuning (before M4). Private content work is done only by the owner and non-Claude tools inside the private clone, and the scorer and reference evaluator live in the private repository (decision 0016).*

**Every paid run** needs the user's approval (decision 0012).

> **Changed 2026-12-10 (decision 0014, #83): the memorisation probe is removed.** It appeared in no stage and no budget line. It is removed rather than costed, for three reasons:
> - **Contamination is controlled by construction.** The primary subject is written after the cutoff and never published, so no probe is needed there.
> - **saas-starter is assumed memorised** and reported apart (section 1). A probe could only confirm that assumption, and a negative probe would not show the absence of memorisation.
> - **No outcome rule reads its result**, while it would compete for the same $99 as the runs that decide the outcome.

## 8. Settled later in decision 0012 (kept for history)

- **The budget.** The four configurations, three workflows, three subjects plus profiles, and repeats for consistency exceed $100 unless the run plan is cut, for example repeats on one subject only, a mid-tier model, or batching.
  - **Correction (2026-12-10, decision 0014):**
    - **Budget:** $99 of API credits is available, not $100 (decision 0012).
    - **Batching:** it cannot drive investigations, which are multi-turn tool loops (decision 0004, amended).
- **The thresholds and the kill rule.**
