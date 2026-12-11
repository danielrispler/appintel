---
status: accepted
date: 2026-12-09
decided-by: the user, in "Acceptance criteria and the kill rule" (#18), two rounds
---

# Acceptance criteria: free gates, floors, two routes to justify AppIntel, four outcomes, and a staged plan with baselines on subscriptions

Details: `docs/evaluation/acceptance-criteria.md`.

## Decision

1. **Only D's measured runs and D's final tuning spend API credits.**
   - Baselines A and C run on subscription-authenticated Claude Code in headless mode.
   - Prompt development uses subscription sessions, mocks and recorded responses.
   - Labels and the rubric judge use the Codex and Antigravity subscriptions.
   - AppIntel's production integration stays on API keys.
2. **Fairness under mixed authentication:**
   - **Model:** the same pinned main model and effort for A, C and D.
   - **Cost:** one cost formula for everyone, tokens × list price, labelled as an estimate. D's billed cost is reported separately.
   - **Budget:** caps via `--max-budget-usd` and `--max-turns` for C.
   - **Latency:** compared only on the same authentication path.
   - **Persistence:** C may keep its own workspace and resume its sessions.
3. **Free engineering gates come first:**
   - security tests;
   - extractor accuracy, including held-out patterns;
   - zero-tolerance invariants;
   - documentation gaps surfaced as questions;
   - applicability across profiles.
4. **Floors for D,** including task-analysis precision and latency targets.
5. **D is justified over C** by quality (two of four axes) or operationally (comparable accuracy, with at most half the lifecycle cost or latency).
6. **Four outcomes:** continue, fall back to "Claude with tools", stop, or inconclusive. An inconclusive result allows one focused follow-up, which needs explicit approval.
7. **First-look scores on held-out and evaluation data are the headline.**
8. **Staged plan:** about $78 of API credits against $99 available. Every paid stage needs explicit approval. There is a cut order, and a protected core.

## Considered options

- **All four configurations on API credits.** Rejected: about $40 more for the same evidence, when an official, permitted CLI path exists for the baselines.
- **D on subscription credentials.** Rejected: it would change the production integration and route a product through a subscription.
- **Comparing latency across authentication paths.** Rejected: throttling differs between the two paths.
- **A stateless C.** Rejected at the user's request: the baseline must be a capable coding agent.
- **A separate $40 development budget.** Not needed. Mocks, recorded responses and subscription work come first, and final tuning is capped at $12.

## Amended by decision 0014 (2026-12-10)

**Corrections pending** in "Evaluation design corrections for the revised scope" (#83) and "Budget, run plan and private-application size" (#112), from `docs/reviews/2026-12-10-audit-assessment.md` §5:
- **Floors and outcomes:** floors become ratios of the scenarios measured (cut 3 made "5 of 6" impossible); the outcome table gets a default row (four combinations were unhandled); C's floors get their own definition.
- **Tolerance:** max(5 points, 2 items).
- **Costs:** unit costs are re-estimated from E5. The mid case is about $9 per application, not $4, and at that rate stages 1–4 do not fit $99.
- **Fallback and inputs:** the $40 API fallback for baselines exceeds the budget; A and C receive the facet semantics; the harness approves each profile's context hash.

**Settled in #83 (2026-12-10),** recorded in `docs/evaluation/acceptance-criteria.md`:
- **Floors.** The change-verification floor is all but one of the N non-trap scenarios actually measured (N − 1 of N when N ≥ 4; all of them when N < 4). It keeps 5 of 6 at N = 6 and stays attainable when cuts remove scenarios. C has its own floors (§4.1): the accuracy floors as for D, the same cost caps, C versus B, and no incremental or latency floor.
- **Tolerance.** τ = max(5 points, 2 items) per accuracy dimension. On the private application, configurations with three runs are compared by median, and τ widens to the larger observed spread. A Route 1 margin on accuracy or evidence quality must also exceed τ (§5).
- **Outcomes.** The first rows dispose of gate results: a first failure means a fix and one rerun; a second failure of the same gate, or a gated extraction class that is not measurable, is a named inconclusive. The remaining rows apply only when every gate passes. In order, they are: inconclusive with a named measurement cause, continue, fall back, stop, continue on floors only, then a default "otherwise inconclusive" (§6).
- **Continue on floors only** (decided by the owner on 2026-12-10). The outcome is Continue when D meets all its floors, C misses its own, and neither route holds. The floors are absolute minimum quality: if the realistic alternative cannot reach them and AppIntel can, building AppIntel is justified. The rule that every gate must pass still applies.
- **Denominators and aggregation** are frozen (§4.2). Recall is against gold and precision against the configuration's own predictions in scope, and τ uses the gold count. The private application decides the per-item dimensions, while scenario dimensions pool every measured scenario. saas-starter is reported separately.
- **Route 2** is one-sided: D is not worse than C by more than τ. Its latency alternative needs C's application analysis on API, which is a budget item for #112; if it is unfunded, latency is dropped from Route 2 (§5).
- **Fairness inputs.** A, C and C_api receive the facet semantics. The harness writes each profile's approved context hash into D's trusted configuration as a recorded setup step (§2).
- **Gates.**
  - **Security:** every applicable test of the 17-test suite.
  - **Extraction:** scored per E2 fact class against M0's complete rosters in a declared scope. A class without items in scope is not measurable, and the held-out comparison is one-sided.
  - **Documentation:** the gaps come only from the five requirements' documentation checks (§3). The requirement 9 fixture is a processor with neither a recorded process nor a reachable subject-targeted deletion.
- **Cost and latency floors apply per run,** for D and C alike. Sums are reported and are used only by the routes.
- **Provisional through #112:** the $8 and $1 cost caps, and the C_api allocation.
- **Run plan.** OTel is removed from stage 2 and the cut order. C_api is added, pending budget approval. No memorisation probe is planned. Every figure, and C_api's place in the cut order, belongs to #112 (§8).
- **Reporting.** Statistical limits are stated with item counts and τ, and saas-starter is reported apart as probably memorised (§9).

> **Amended 2026-12-11 (decision 0016, #174).** Pointers to the closed #84 now point to #112; its figures are set in `docs/evaluation/sizing-and-run-plan.md`. $78 is a ceiling, not an authorisation. A schema-invalid document is not retried: it is scored as missing and reported as a separate validity rate. Each run's record fields are listed in decision 0016 §7.
