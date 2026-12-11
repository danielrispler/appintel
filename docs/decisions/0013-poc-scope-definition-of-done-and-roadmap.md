---
status: accepted
date: 2026-12-09
decided-by: the user, in "PoC scope, definition of done, cost estimate and roadmap" (#70), two rounds
---

# PoC scope: one CLI over decisions 0001 to 0012, done means an honest outcome, seven milestones with working deliverables

Details: `docs/product/poc-scope.md`. This decision reaches the planning destination.

## Decision

1. **The PoC is one Rust CLI on macOS and Linux** that implements decisions 0001 to 0012 and all three workflows.
   - Out of scope: MCP, Skills, Hooks, CI, hosted mode, UI, Windows, other packs.
   - The runtime observation interface and the OTel fixtures are kept, while the OTLP file adapter is optional and cut first.
2. **One manual end-to-end demonstration** shows Claude Code using `task` and `verify` before, during and after a real feature on saas-starter, using the CLI only. It is not evaluation evidence.
3. **Done means an honest outcome:**
   - the dataset was frozen first;
   - the gates pass;
   - all three workflows run;
   - the evaluation report states continue, fall back, stop or inconclusive.

   A documented inconclusive outcome is valid when budget or a material blocker prevents completion.
4. **Subscriptions before API credits.** The estimate is about $83 against $99 available, and every paid stage needs explicit approval. The estimate is not an authorisation.
5. **The user's labelling work is minimised without lowering quality:**
   - constructed facts carry the headline numbers;
   - discovered labels go through deterministic validation, agreement of two model families, and adjudication by a third agent;
   - agreed items are sampled at 10% or 20% depending on validation;
   - the user reviews only the highest-risk expectations and substantive unresolved disagreements.

   This refines decision 0009.
6. **Seven milestones, M0 to M6.** Each has a working deliverable, integration tests and a named exit. Independent tickets run in parallel. The dataset (M0) is frozen before implementation (*amended 2026-12-11, decision 0016: before AI-layer tuning, per 0015 §7*), and the evaluation subjects are first run in stage 0.
7. **No phase starts without the user's explicit approval.** The next approval follows an independent review of the plan.

## Considered options

- **Demonstrating through an MCP server or Hooks.** Rejected: the CLI shows the lifecycle without building delivery machinery that the PoC excludes.
- **The demonstration on the development set (juice-shop).** Rejected: saas-starter is realistic and shareable, and after evaluation it no longer needs protecting.
- **Done means a winning result.** Rejected: it would pressure the evaluation. Every outcome is a valid end.
- **Fixed 15% sampling for every label (0009).** Refined: rates now depend on deterministic validation, and a third agent adjudicates before anything reaches the user.

## Amended by decision 0014 (2026-12-10)

**Scope narrowed, same depth:** TypeScript only, macOS only, five GDPR requirements, runtime observation deferred, all three workflows kept. The roadmap and cost estimate are revised after the experiments and remediation tickets. M0 is not authorised.

## Amended by decision 0015 (2026-12-10)

[Decision 0015](0015-provisional-stack-and-build-first.md) starts the roadmap with M1, the deterministic walking skeleton. M0 moves before M4, when AI-layer tuning begins.
The development corpus remains the evaluation exclusion list. Implementers and prompt work have no access to the evaluation application or labels until the dataset is frozen.
   *Amended 2026-12-11 (decision 0016): the guard lasts until final scoring of the evaluation runs, not only until the freeze.*
