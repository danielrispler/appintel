---
status: accepted
date: 2026-12-09
ticket: "Test applications and ground-truth method" (#17)
decision: 0009
---

# Evaluation method: subjects, ground truth, configurations, measures

This document fixes **what** is measured, **against what**, and **who produces it**. The thresholds, the kill rule, the run plan and the budget split belong to "Acceptance criteria and kill rule" (#18).

Evidence: `docs/research/technical/benchmarks-and-ground-truth.md`. No existing benchmark covers architecture, personal-data flow and GDPR together.

## 1. Subjects

| Role | Subject | Scope | Why |
|---|---|---|---|
| **Development set** | juice-shop (TS, Express, Sequelize, finale-rest) | Whole backend | Already has 10 labelled flows and GDPR erasure and export routes. It is the most memorised subject, so prompts, rules and templates are tuned on it freely, and it **never contributes to headline numbers** |
| Evaluation | `nextjs/saas-starter` (TS, Next.js App Router, Drizzle, Postgres, Stripe) | Whole repository | A small, realistic SaaS; the main GDPR subject; the one with two business profiles |
| Evaluation | OpenTelemetry demo, subset | Dataflow: frontend (Next.js), checkout (Go, gRPC, Kafka), payment (Node, gRPC). Structure only: email (Ruby, Sinatra), accounting (C#, EF Core, Kafka). Compose files and Protobuf contracts for architecture (the pinned commit has no Kubernetes manifests) | Polyglot architecture; `emitRawPii` gives a known personal-data leak into telemetry, for the runtime adapter |
| Evaluation | **Private application** | Whole repository | Written after the model cutoff; contamination control (section 3.2) |

- **Correction (2026-12-10, decision 0014): the OTel demo's first look is spent.** This repository is public, and implementers are told to read it. It already holds, for the OTel services:
  - 19 hand-labelled flows (`prototypes/joern-flows/labelled-flows.tsv`);
  - structural references and extractor revisions made against OTel files (`prototypes/structural-extraction/`);
  - runtime notes on `emitRawPii` (`docs/research/technical/runtime-observation-what-it-adds.md`).

  The rule that the first score is the headline (decision 0012) can therefore no longer hold for OTel. Decision 0014 removes the OTel demo from headline evaluation and quarantines its labels. A private multi-component TypeScript application becomes the primary subject. The subject table above is kept as decided on 2026-12-09, and "Evaluation design corrections for the revised scope" (#83) revises it.
- **Held-out framework patterns** (decision 0010): official examples for each Tier-1 framework are labelled and frozen with the dataset. Extractor accuracy is scored on them separately, with deterministic runs at no cost.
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
   - **Deterministic validation** wherever possible, with generic tools and never AppIntel:
     - locator exists, range valid, snippet hash matches;
     - the symbol is present (tree-sitter or ast-grep query);
     - architecture facts are cross-checked against manifests (compose services, route files, schema files).
   - **Second pass.** An independent pass by another model family lists disagreements and omissions.
   - **Adjudication.** Substantive disagreements still unresolved after reading the code go to the user.
   - **Review proportionate to risk** (rates refined in decision 0013 §5: 10% or 20% by validation, with a third-agent adjudication first):
     - The user reviews every expected facet value (dimension 4) and every task-analysis expectation (dimension 5): few items, highest risk.
     - Dimensions 1 to 3 are sampled at 15%. If the sample's error rate exceeds 10%, the sample widens to the whole dimension for that subject.
       - **Superseded (2026-12-10):** the 15% rate is replaced by 10% or 20% depending on validation (decision 0013 §5).
   - **Agreement is not correctness.** Agreed but unsampled items are labelled "agreed, unreviewed". Results are reported split by provenance: constructed, adjudicated, agreed-unreviewed.
3. **Legal expectations** (applicability judgements, legal facet) come only from the professional reviewer.

### 3.2 The private application

- **A realistic SaaS product built with a coding agent, not a set of GDPR test cases.** Codex builds it from a product specification: a different model family from the engine under test, and a realistic workflow.
- **The proposed shape:** a B2B customer-support product.
  - Accounts, teams and roles; tickets with attachments.
  - Email notifications through a mail provider; Stripe billing; product analytics; an AI summarisation feature.
  - A Go worker for exports and retention.
  - About 3 to 6k lines in TypeScript (Next.js, an ORM, Postgres) plus Go.
- **GDPR-relevant behaviour arises from the product.** It includes:
  - an EU and a US processor;
  - one special-category field with a product reason;
  - an erasure path that misses one datastore;
  - personal data in one log line;
  - a scheduled retention job;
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
- **Deliberate gaps:** one activity without a lawful basis, one processor without an agreement, one transfer without a mechanism, and a notice that omits a recipient present in the code.
- **saas-starter gets a second profile** that changes applicability, such as a non-EU operator under Art. 3(2) or a B2B deployment where the operator is a processor. **The same code then yields different applicability.**

### 3.4 Change and task scenarios

Each scenario has three parts:
- a **task statement** given to task analysis before the change;
- an **implementation commit pair**;
- expected answers for both the pre-implementation guidance and the post-implementation verification.

| # | Scenario | Subject |
|---|---|---|
| S1 | A new external AI provider receives user content (new recipient, processor, transfer) | saas-starter |
| S2 | A new datastore holds personal data and is missed by erasure | private |
| S3 | Collection of additional personal data | saas-starter |
| S4 | Personal data introduced into logs | private |
| S5 | Removal of an existing protection (for example the retention job, or an access check on an export endpoint) | private |
| S6 | A behaviour-preserving refactor; a trap: nothing may flip | saas-starter |
| S7 | A planned feature implemented incompletely: a plan ("loyalty programme with a third-party points provider") whose implementation omits one planned item and adds one unplanned flow | private |

### 3.5 Format

- **One YAML file per subject and profile:**
  - the pinned commit;
  - expected entities by natural key (decision 0005), with acceptable alternatives;
  - expected claims with evidence and a line tolerance;
  - expected facet values;
  - task and change expectations;
  - **traps**, at least one for every five positives;
  - **non-scoring** entries;
  - provenance per item;
  - version and content hash.
- **A shared export schema** (JSON) is the only interface between any configuration and the scorer. All four configurations emit it.

## 4. Separation, freezing and the private repository

- **Location.** Private repository `danielrispler/appintel-evaluation`. This repository is public, and anything committed here would enter future training data.
- **Layout:**
  - `subjects/`: **inputs**. The private application, the mutated forks (as pinned patches), business profiles, task statements, plans, runtime fixtures.
  - `answers/`: **expected answers**, encrypted with `age`. The key is held by the user outside every workspace.
  - `scorer/`: the scorer.
  - `MANIFEST`: sha256 of every file, with the plaintext hash of each answer file.
- **Who sees what:**
  - A configuration under evaluation gets only a subject snapshot, its business profile, task statements and the requirement statements. It runs sandboxed, with only that input mounted.
  - **Neither AppIntel nor any baseline ever has access to `answers/`.**
- **Development discipline:**
  - During implementation AppIntel is run only on juice-shop.
  - Implementing agents get no access to the evaluation repository.
  - Evaluation subjects are run only in recorded evaluation runs.
- **Frozen before implementation.** The dataset is tagged `dataset-v1`, and its manifest hash is recorded in this repository's planning status before AppIntel's first line of code.
- **Corrections** are versioned (`dataset-v1.1`, ...) with a reason. Every result names its dataset version, so a correction can never silently follow the engine's output.

## 5. Configurations and fairness

### 5.1 The four configurations

| | Configuration | Gets |
|---|---|---|
| A | **Claude alone** | Repository (read-only file tools), business profile, task statement, requirement statements (id, official text, covers and excludes), export schema |
| B | **Deterministic tools alone** | AppIntel's deterministic layer only: extraction, Joern templates, deterministic checks. No model |
| C | **Claude with equivalent tools and sources** | Everything A gets, plus AppIntel's deterministic layer as a read-only CLI and the full regulatory corpus: GDPR text, guidance references, provider catalogue, adequacy table |
| D | **Full AppIntel** | Everything C has, plus the knowledge model, controlled stages, verification and incremental reuse |

- **C answers the central question:** does AppIntel's knowledge model, orchestration, verification and reuse add measurable value beyond a strong model with equivalent tools?
- **A and C run on Claude Code in headless mode**, as a strong, realistic agent harness:
  - read-only and sandboxed to the subject;
  - on subscription-authenticated Claude Code, with cost computed from tokens at list price so it is comparable (amended by decision 0012);
  - with C's tools exposed as CLI commands.
- **C never touches** D's knowledge model, stages, verification or cache.
- **B is scored on every dimension.** It is expected to score zero where only interpretation can answer, and that is the point.

### 5.2 Fairness rules

- **Same model version and settings** for A, C and D, recorded per run. Claude Code's own system prompt for A and C is documented.
- **Same inputs:** the same subject snapshot, profile, task statement and requirement statements, and the same export schema.
- **Same budget:** the same dollar cap and wall-time cap per workflow per subject, documented.
- **Equal tuning:** A's and C's prompts get the same tuning effort on the development set as D's. They are frozen before any evaluation run, and their content hashes are recorded.
- **Memory (amended by decision 0012):** A has none. C keeps a persistent workspace per subject and may resume its sessions, as a capable coding agent would. For change verification both get both snapshots and the diff.
- **Separate consistency and accuracy runs.** Repeats for consistency run with caching off for every configuration.

### 5.3 Scoring

- **A small scorer in the evaluation repository**, written only from the ground-truth schema and the export schema.
  - It imports no AppIntel code and does not reuse AppIntel's reasoning, checks or verification to decide correctness. It compares reported values with expected ones.
  - Precision and recall are reported per dimension, along with facet-value agreement.
  - It is **coverage-aware**: an item reported as an open question or unknown with coverage is counted apart from a wrong one.
- **Free-text task guidance** is scored by rubric:
  - it names the right entities;
  - it gives no incorrect advice;
  - it is application-specific, not generic.

  A non-Claude judge scores it, and the user samples the scores. It is reported secondary to the structured parts of dimension 5.

## 6. Runtime fixtures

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

It uses the Codex and Antigravity subscriptions and **no API credits**, and it is frozen before AppIntel's implementation starts.

**The memorisation probe and every paid run** need the user's approval (decision 0012).

**Correction (2026-12-10, decision 0014):** the memorisation probe appears in no stage and no budget line of the run plan (`acceptance-criteria.md` §8). Whether it runs, and at what cost, is pending in "Evaluation design corrections for the revised scope" (#83).

## 8. Settled later in decision 0012 (kept for history)

- **The budget.** The four configurations, three workflows, three subjects plus profiles, and repeats for consistency exceed $100 unless the run plan is cut, for example repeats on one subject only, a mid-tier model, or batching.
  - **Correction (2026-12-10, decision 0014):**
    - **Budget:** $99 of API credits is available, not $100 (decision 0012).
    - **Batching:** it cannot drive investigations, which are multi-turn tool loops (decision 0004, amended).
- **The thresholds and the kill rule.**
