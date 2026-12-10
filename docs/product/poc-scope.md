---
status: accepted
date: 2026-12-09
ticket: "PoC scope, definition of done, cost estimate and roadmap" (#70)
decision: 0013
---

# PoC scope, definition of done, cost and roadmap

> **Amended by decision 0014 (2026-12-10).** The scope is narrower with the same depth: TypeScript only (Next.js, Express, Prisma, Drizzle), macOS only, five GDPR requirements, runtime observation deferred. Decisions 0001 and 0003 are reopened pending experiments E1, E2 and E3. The roadmap and cost below are revised after the experiments; until then this text records what was decided on 2026-12-09.

This is assembled from decisions 0001 to 0012 and adds no new design. Approving it reached the planning destination.

**Nothing in this document authorises starting work or spending money.** M0 starts only after the user approves the next phase, which follows an independent review of this plan. Every paid step needs its own approval.

## 1. What the PoC builds

| Area | Content | Decisions |
|---|---|---|
| Binary and setup | One Rust binary, `appintel`, on macOS and Linux. An environment manager for pinned PostgreSQL, JDK and Joern, checked by checksum. The Joern sandbox. Trusted configuration | 0001, 0008 |
| Storage | Units, unit versions, manifests and working states; claims, evidence, verification records, executions and questions; the petgraph projection | 0001, 0005 |
| Deterministic layer | Extractor interface with capability declarations; Tier-1 extractors (TS/JS, Go) and generic structure for the rest; artifact parsers; structural index; Joern adapter with fixed templates | 0003, 0010 |
| Knowledge and verification | Entity kinds and natural keys, with one-to-one continuity links; declarative claim types; flows; accumulation; standing; the five combinators; confidence; the four human decisions as recorded files, which count only when their hash is in trusted configuration (changed 2026-12-10, #85) | 0002, 0005, 0006 |
| AI layer | Our own HTTP client with structured outputs and prompt caching; read-only tools plus the two proposal tools; objectives (architecture, business processes, data inventory, flow confirmation, GDPR coverage, business-context extraction, explain finding); budgets; read-set caching; egress controls | 0004, 0008 |
| GDPR pack | 13 requirements; three facets; catalogue and adequacy entries for the subjects' providers; plan scope | 0007 |
| Business context | Declarations, proposals and the skeleton; grouped acceptance; approved versions; impact of proposed changes; questions | 0011 |
| Workflows (CLI) | `analyze`, `task` (with a plan), `verify` (across two snapshots or a working state), `questions`, `context`, `report` | 0004 |
| Outputs | JSON export in the evaluation's shared schema; a Markdown report with Mermaid views; coverage statements | 0005, 0006, 0009 |
| Runtime observations | **The observation interface and the OTel fixtures are kept; the OTLP file adapter is optional** and is cut first | 0009, this decision |
| Evaluation tooling | Baseline harness for A and C: Claude Code in headless mode, with the deterministic CLI for C | 0009, 0012 |

**Not in the PoC:**
- an MCP server, Skills, Hooks, or CI and pull-request integration;
- hosted mode;
- an Excalidraw export;
- SCIP, Graphify, Opengrep;
- Windows;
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
1. `dataset-v1` was frozen and hashed before implementation began.
2. All engineering gates pass (0012 §3).
3. All three workflows run end to end on juice-shop and on every evaluation subject, both deterministic-only and with AI.
4. The evaluation has run and its report states one of the four outcomes with its evidence. The outcomes are continue, fall back, stop and inconclusive. **A documented inconclusive outcome is a valid end** when budget limits or a material blocker prevented completing the evaluation; the report then names the missing comparison and the focused follow-up that would settle it.
5. The demonstration has been recorded, or explicitly waived by the user.
6. Setup documentation and known gaps are written, and decisions are updated wherever implementation superseded them.

Fall back, stop and inconclusive all count as done. The professional legal review is not part of done, and its absence stays labelled.

## 4. Cost

| Resource | Estimate | Rule |
|---|---|---|
| Subscriptions | Codex and Antigravity: build the private application, draft and cross-check labels, judge free-text guidance. Claude Code: development, prompt experiments, baselines A and C, the demonstration | **Used before any API credit** |
| API credits | Final tuning ≤ $12, evaluation about $66, demonstration under $5: **about $83 against $99 available** | **An estimate, not an authorisation.** Every paid stage is approved separately |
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

Each milestone ends in a working deliverable with integration tests.

| Milestone | Content | Working deliverable and exit | Can run in parallel | User approval |
|---|---|---|---|---|
| **M0 Dataset** | Private application specification, Codex build, reconciliation; profiles; mutations; scenarios S1 to S7; held-out patterns; OTel trace fixtures; labels; export schema; scorer | `dataset-v1` frozen, with its hash recorded in `docs/planning/status.md`; the scorer passes its self-tests | Labels per subject; profiles; held-out patterns | To start the next phase (after the independent review) |
| **M1 Foundation** | Workspace and CLI; environment manager; trusted configuration; storage schema; two spikes (Joern sandbox paths under `srt --debug`, and Next.js TSX and server actions) | `appintel` installs its pinned tools and initialises storage; security tests 1 to 3, 8 and 11 pass; spike findings recorded | The spikes alongside the foundation | To start implementation |
| **M2 Deterministic layer** | Extractor interface; Tier-1 extractors; artifacts; structural index; Joern adapter; deterministic claims; JSON export | `appintel analyze --deterministic-only` on juice-shop produces structural claims and an export | Each framework extractor; artifact parsers; Joern adapter | |
| **M3 Knowledge and evaluation core** | Standing, verification records, combinators, confidence; GDPR pack; business context with approval and impact; questions; reports | Deterministic-only facet results and a report on juice-shop; invariant and truth-table tests pass | Pack; business context; reports | |
| **M4 AI layer** | Client; tools; objectives; budgets; caching; egress; mock client and recorded responses; prompt work on the subscription; final tuning | All objectives run on juice-shop; security tests 4 to 7, 9 and 10 pass | Objectives once the tool layer exists | The ≤ $12 tuning spend |
| **M5 Workflows** | Task analysis with plans; change verification with working states and reuse; the A and C harness; optionally, the OTLP adapter | All three workflows on juice-shop; equivalence on development scenarios | Harness alongside the workflows | |
| **M6 Evaluation** | Stage 0, then the paid stages 1 to 4 (0012 §8); then the demonstration | Report with its outcome; demonstration recording | | Each paid stage; the demonstration |

- **The evaluation subjects are first run in stage 0,** never earlier.
- **M0 precedes implementation,** so the dataset stays independent. The two M1 spikes touch only juice-shop and the Joern install, so they could run as throwaway prototypes during M0 if the user approves that. This would shorten the critical path.
- **After approval, M0 to M5 are broken into routed tickets** (tier and effort). The user sees the ticket list before any ticket runs. Independent tickets run in parallel worktrees and merge only with green integration tests.

## 7. Top risks and their decided responses

| Risk | Response |
|---|---|
| Joern on TSX or server actions | Lightweight complement first, then declared partial (0010) |
| API cost overrun | Pilot gate; cut order; protected core (0012) |
| Subscription limits or terms for baselines | Spread runs; fall back to API for about $40 (0012) |
| Labelling effort | Constructed facts first; validation and agent adjudication (section 5) |
| Scope too large for agent implementation | Milestone exits with working deliverables; the runtime adapter is cut first |
| Inconclusive results | A documented outcome, with one focused, approved follow-up (0012) |
