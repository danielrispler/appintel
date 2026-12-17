---
status: accepted
date: 2026-12-09
ticket: "PoC scope, definition of done, cost estimate and roadmap" (#70)
decision: 0013
---

# PoC scope, definition of done, cost and roadmap

> **Amended by decision 0014 (2026-12-10).** The scope is narrower with the same depth: TypeScript only (Next.js, Express, Prisma, Drizzle), macOS only, five GDPR requirements, runtime observation deferred.

> **Amended by [decision 0015](../decisions/0015-provisional-stack-and-build-first.md) (2026-12-10).** The provisional stack is SQLite, petgraph, Oxc and Opengrep. The experiments stop, M1 starts the roadmap, and M0 moves before M4 with the same contamination guard.

The owner approved starting with M1 in decision 0015. Every paid step needs its own approval.

## 1. What the PoC builds

| Area | Content | Decisions |
|---|---|---|
| Binary and setup | One Rust binary, `appintel`, on macOS. An environment manager for pinned Opengrep v2.1.0, checked by checksum and run under `sandbox-exec`. Trusted configuration | 0008, 0015 |
| Storage | SQLite in WAL mode with `synchronous=FULL` behind a store interface, outside the analysed repository. Units, unit versions, manifests and working states; claims, evidence, verification records, executions and questions; the petgraph projection | 0001, 0005, 0015 |
| Deterministic layer | Extractor interface with capability declarations; Oxc for TypeScript structure; framework and artifact extractors; structural index; Opengrep adapter with anchored interfile taint queries and AppIntel’s own rules | 0003, 0010, 0015 |
| Knowledge and verification | Entity kinds and natural keys, with one-to-one continuity links; declarative claim types; flows; accumulation; standing; the five combinators; confidence; the four human decisions as recorded files, which count only when their hash is in trusted configuration (changed 2026-12-10, #85) | 0002, 0005, 0006 |
| AI layer | Our own HTTP client with structured outputs and prompt caching; read-only tools plus the two proposal tools; objectives (architecture, business processes, data inventory, flow confirmation, GDPR coverage, business-context extraction, explain finding); budgets; read-set caching; egress controls | 0004, 0008 |
| GDPR pack | Five of the 13 authored requirements evaluated in depth; three facets; catalogue and adequacy entries for the subjects' providers; plan scope | 0007, 0014 |
| Business context | Declarations, proposals and the skeleton; grouped acceptance; approved versions; impact of proposed changes; questions | 0011 |
| Workflows (CLI) | `analyze`, `task` (with a plan), `verify` (across two snapshots or a working state), `questions`, `context`, `report` | 0004 |
| Outputs | JSON export in the evaluation's shared schema; a Markdown report with Mermaid views; coverage statements | 0005, 0006, 0009 |
| Runtime observations | Runtime observation stays in the model. The OTLP file adapter is deferred | 0014 |
| Evaluation tooling | Baseline harness for A and C: Claude Code in headless mode, with the deterministic CLI for C | 0009, 0012 |

**Not in the PoC:**
- an MCP server, Skills, Hooks, or CI and pull-request integration;
- hosted mode;
- an Excalidraw export;
- SCIP, Graphify, Joern and Tier-2 generic extraction;
- Linux and Windows;
- further GDPR coverage or other packs;
- a UI;
- team approval of context;
- Kubernetes, Terraform and live infrastructure.

## 2. End-to-end demonstration

**One manual demonstration** shows the full lifecycle on a real feature:
1. Claude Code runs `appintel task` before implementing.
2. It runs `appintel verify` against its working state while it works.
3. It runs `appintel verify` again on the finished change.

How it is set up:
- **When and where:** after M6, on saas-starter. The subject is public, so the recording can be shared. The feature is not one of the evaluation scenarios, for example account data export under Art. 20.
- **Integration:** only the CLI and the documented setup (trusted configuration, `excludedCommands`). No MCP, Skills or Hooks.
- **Cost:** AppIntel's own AI calls use API credits, estimated at under $5, and need approval. Claude Code runs on the subscription.
- **What it shows:** usability and the lifecycle. **It is not evaluation evidence.**

## 3. Definition of done

The PoC is done when all of these hold:
1. `dataset-v1` was frozen and hashed in M0 before AI-layer tuning in M4.
2. All engineering gates pass (0012 §3).
3. All three workflows run end to end on the development corpus and on every evaluation subject, both deterministic-only and with AI.
4. The evaluation has run and its report states one of the four outcomes with its evidence. The outcomes are continue, fall back, stop and inconclusive. **A documented inconclusive outcome is a valid end** when budget limits or a material blocker prevented completing the evaluation; the report then names the missing comparison and the focused follow-up that would settle it.
5. The demonstration has been recorded, or explicitly waived by the user.
6. Setup documentation and known gaps are written, and decisions are updated wherever implementation superseded them.

Fall back, stop and inconclusive all count as done. The professional legal review is not part of done, and its absence stays labelled.

## 4. Cost

| Resource | Estimate | Rule |
|---|---|---|
| Subscriptions | Codex and Antigravity: build the private application, draft and cross-check labels, judge free-text guidance. Claude Code: development, prompt experiments, baselines A and C, the demonstration | **Used before any API credit** |
| API credits | Decision 0015 provisionally estimates $0.22–1.18 per bounded D investigation from E5. M0 sets the private application size, investigations per run and whether C_api fits. M4 re-estimates costs before paid work | **An estimate, not an authorisation.** Every paid stage is approved separately |
| User's time | About 6 to 10 hours (section 5) | |
| Legal review | External, optional for the PoC | |
| Implementation | About 30 to 40 routed tickets, roughly one third `strong` (assumption) | |

## 5. Reducing the user's labelling work without losing quality

This refines the review rates in decision 0009:
- **Constructed facts carry the headline numbers** and need no labelling.
- **Every discovered label goes through deterministic validation:**
  - locator, range and snippet hash;
  - symbol presence;
  - cross-checks against manifests.
- **Two independent model families must agree.** A third independent agent reads the code and adjudicates disagreements, recording its reasoning.
- **Only substantive disagreements that remain unresolved after that reach the user.**
- **Sampling of agreed items depends on the evidence:**

| Agreed item | Sample rate |
|---|---|
| Passed deterministic validation, two families agree | 10% |
| Could not be validated deterministically | 20% |

- **If a sample's error rate exceeds 10%,** the whole dimension for that subject goes to review.
- **The user still reviews** the specification of the private application, the profiles, every expected facet value and every task expectation. There are few of these, and they carry the most risk.

## 6. Roadmap

Each milestone ends in a working deliverable with integration tests. The development corpus is codu, sea-notes, ecommerce-platform, chadnext and skateshop. M1 and M2 report extraction and confirmation quality on a further development-corpus repository before M0 builds the evaluation dataset.

| Milestone | Content | Working deliverable and exit | Can run in parallel | User approval |
|---|---|---|---|---|
| **M1 Deterministic walking skeleton** | Workspace and CLI; environment manager with pinned Opengrep and checksum; trusted configuration and store outside the analysed repository; SQLite schema behind the store interface; petgraph projection; Oxc extractor ported from E2 arm X with its tests; Opengrep adapter with anchored queries; `sandbox-exec` profile; claim and evidence records (0002, 0005, 0006) | `appintel analyze --deterministic-only` runs on codu. It extracts structural facts with Oxc and stores them with their evidence in SQLite, confirms candidate flows with sandboxed Opengrep, materialises claims with origin and standing, and exports JSON. Security tests 1 to 3, 8 and 10 to 13 pass. The ported extractor reproduces E2 tuning facts within its tuning scores. Every stored claim traces to evidence. A second run on the unchanged repository reuses its results | | Starting with M1 approved in 0015 |
| **M2 Deterministic layer** (amended 2026-12-10, #110: the framework extractors shipped in M1; M2 is now the deterministic facts M3's five requirements need, general architecture facts, function-level attribution, the structural index per snapshot and one score on ecom at exit; k8s, IaC, proto, OpenAPI and CDK parsers are dropped from the PoC, since none occur in the development corpus. The spec in #110 governs) | Remaining deterministic layer: all framework extractors for Next.js App Router (including server actions), Express, Prisma and Drizzle; artifact parsers; structural index; K-stitch spike on Opengrep; deterministic claims and JSON export | `appintel analyze --deterministic-only` produces structural claims and an export on the development corpus. The K-stitch spike measures confirmation quality over Oxc call edges | Framework extractors; artifact parsers; K-stitch spike | |
| **M3 Knowledge and evaluation core** | Standing, verification records, combinators, confidence; GDPR pack; business context with approval and impact; questions; reports | Deterministic-only facet results and a report on the development corpus; invariant and truth-table tests pass | Pack; business context; reports | |
| **M0 Dataset (before M4)** | Private application specification, Codex build, reconciliation; profiles; mutations; scenarios S1 to S7; held-out patterns; labels; export schema; scorer; evaluation sizing and run plan | `dataset-v1` frozen, with its hash recorded in `docs/planning/status.md`; the scorer passes its self-tests | Labels per subject; profiles; held-out patterns | |
| **M4 AI layer** | Client; tools; objectives; budgets; caching; egress; mock client and recorded responses; prompt work on the subscription; final tuning | All objectives run on the development corpus; security tests 4 to 7 and 9 pass; the flow-recall measurement is run and its outcome reported, whatever it is (added 2026-12-15, #193). *Amended 2026-12-17 (decision 0018): "on the development corpus" means through the subscription script; D's own client runs in a separately approved paid stage, which #193 needs to be final and M6 needs to start* | Objectives once the tool layer exists | Paid tuning, after re-estimating cost |
| **M5 Workflows** | Task analysis with plans; change verification with working states and reuse; the A and C harness | All three workflows on the development corpus; equivalence on development scenarios | Harness alongside the workflows | |
| **M6 Evaluation** | Stage 0, then the paid stages 1 to 4 (0012 §8); then the demonstration | Report with its outcome; demonstration recording | | Each paid stage and the demonstration |

- **The evaluation subjects are first run in stage 0.**
- **M0 precedes M4.** Implementers and prompt work have no access to the evaluation application or its labels until the dataset is frozen. The development corpus is its exclusion list. *Amended 2026-12-11 (decision 0016, #174): the guard lasts until final scoring of the evaluation runs, not only until the freeze.*
- **Implementation spikes have a stated question, a time box and an exit.** The K-stitch spike checks how much recall improves when Opengrep segments are chained over resolved Oxc call edges. The checker choice becomes a spike when unresolved fields matter on a real subject.
- **After approval, the milestones are broken into routed tickets** (tier and effort). The user sees the ticket list before any ticket runs. Independent tickets run in parallel worktrees and merge only with green integration tests.

## 7. Top risks and their decided responses

| Risk | Response |
|---|---|
| **Major: low dataflow recall, including cross-file flows** (raised 2026-12-15). Opengrep credits 1 of 53 flows on three further development repositories and 2 of 12 on its tuning ones. D may miss its flow floor (recall 0.70), which can lead to the Stop outcome (0012) | Keep unconfirmed flows unknown and report coverage. Chaining (#108) and exact-position rules (#190) were no-gos, and Opengrep experiments have stopped. M4 measures whether evidence-backed investigations make up for it, with verification standards unchanged (#193, `docs/evaluation/m4-flow-recall-measurement.md`). The owner sees the outcome before any paid M6 stage |
| API cost overrun | Pilot gate; cut order; protected core (0012) |
| Subscription limits or terms for baselines | Spread runs. Use an API fallback only if it fits the run plan and receives separate approval (0012, 0015) |
| Labelling effort | Constructed facts first; validation and agent adjudication (section 5) |
| Scope too large for agent implementation | Milestone exits with working deliverables |
| Inconclusive results | A documented outcome, with one focused, approved follow-up (0012) |
