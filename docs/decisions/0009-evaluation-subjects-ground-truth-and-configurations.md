---
status: accepted
date: 2026-12-09
decided-by: the user, in "Test applications and ground-truth method" (#17), two rounds
---

# Evaluation: development and evaluation subjects, ground truth by construction, private frozen answers, four fair configurations

The full method is `docs/evaluation/method.md`. Thresholds and the run plan are decided in decision 0012. Decisions 0012 (subscription baselines, a capable C) and 0013 (sampling rates) refine points 3 and 7.

## Decision

1. **Subjects.**
   - juice-shop is the development set and never contributes to headline numbers.
   - The evaluation set is three subjects:
     - saas-starter, with two business profiles;
     - a subset of the OpenTelemetry demo: TS, Go and JS with dataflow, Ruby and C# structure only;
     - a private SaaS application built by a coding agent after the model cutoff.
2. **Seven accuracy dimensions:** architecture, personal-data inventory, flows, GDPR technical and documentation facets, task analysis, change verification, and evidence quality.
   - Five operational measures: cost, latency, consistency, knowledge reuse, and incremental efficiency with result equivalence.
   - All three workflows are evaluated.
   - The legal facet waits for professional review.
3. **Ground truth.**
   - Headline recall is computed on facts specified by construction.
   - Labels in public code are drafted by a non-Claude model with precise evidence, then validated deterministically. Another model family cross-checks them, and the user adjudicates substantive disagreements.
   - Human review is proportionate to risk. Agreement alone never counts as correctness, and results are reported by provenance.
4. **Business profiles are inputs with deliberate gaps.** Expected facet values are derived from profile and code. One codebase with two profiles demonstrates context-dependent applicability.
5. **Seven change and task scenarios.** Each pairs pre-implementation guidance with post-implementation verification.
6. **Answers are private, separated and frozen.**
   - Everything lives in the private repository `danielrispler/appintel-evaluation`.
   - Inputs and answers are kept apart, with answers encrypted. No configuration ever sees the answers.
   - The dataset is frozen and hashed before AppIntel's implementation. Corrections are versioned with reasons.
7. **Four configurations:**
   - A, Claude alone;
   - B, deterministic tools alone;
   - C, Claude with equivalent tools and sources;
   - D, full AppIntel.

   A and C run on Claude Code in headless mode. Fairness is ensured by the same model, inputs, budget and tuning effort, with prompts frozen and hashed.
8. **A small independent scorer** compares reported values with expected ones, through one shared export schema. It reuses none of AppIntel's logic.
9. **Building the dataset is the first execution phase,** after planning approval, using subscriptions and no API credits.

## Considered options

- **Juice Shop as an evaluation subject.** Rejected: it is the most memorised subject, and we tune on it.
- **Claude-drafted labels.** Rejected: they share the engine's blind spots and would overstate recall.
- **A private application written as a GDPR test checklist.** Rejected in favour of a realistic product built by a coding agent, reconciled against its specification.
- **Inspect or promptfoo.** Rejected: AppIntel already records executions and caches by input fingerprint, and the scorer must stay independent of AppIntel anyway.
- **Configuration C as an ablation of AppIntel's own tool loop.** Rejected: a strong external agent harness with equivalent tools is the fairer and harder baseline.
- **Ground truth in this public repository.** Rejected: it would leak into training data and into the development sessions.

## Amended by decision 0014 (2026-12-10)

**Subjects:** the OTel demo leaves headline evaluation and its committed labels are quarantined. The primary subject is a private, multi-component TypeScript application sized from E5.

**Development set:** the E1/E2 corpus plus juice-shop, recorded as an exclusion list for the dataset.

**Configurations:** C stays the primary baseline. A limited C_api arm (D's client, tools, model and effort, without the knowledge model) is added for attribution, subject to budget approval. This does not reverse the rejection below: C is not replaced.

**Labelling:** the adjudicating model must be pinned, because Antigravity also serves Claude. Expected requirement results are labelled by `docs/knowledge/verification.md` §3.8: the constructed truth, the admissible automated output and the detection recall are recorded and scored separately (#82).

Details in "Evaluation design corrections for the revised scope" (#83).
