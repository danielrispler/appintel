---
status: accepted
date: 2026-12-09
decided-by: the user, in "Claim statuses and the rules for moving between them" (#14)
---

# Claims carry a derived standing; evidence carries its origin

The brief's six epistemic labels (observed fact, user-declared, AI-inferred hypothesis, verified, contradictory, unknown) are not one list. They mix where evidence came from with how well a claim is established. They are split into two fields:

- **Origin**, on each piece of evidence: static observation, runtime observation, user declaration, documented, or AI inference.
- **Standing**, on each claim: proposed, supported, verified, contradicted or withdrawn. Standing is always derived from the claim's evidence and verification history, and is never set by hand or by a model.

## Rules

1. **Several origins per claim.** A claim may have evidence from several origins. Origins carry no fixed trust ranking: evidence is weighed by authority, freshness, relevance and provenance.
2. **AI cannot verify.** An AI conclusion enters as **proposed**.
   - It becomes **supported** only when a non-AI check confirms that the cited evidence exists and is relevant.
   - It becomes **verified** only when the claim type's explicit verification criteria pass by a method other than the AI.
   - The AI investigates freely: it chooses tools, forms hypotheses and interprets results.
3. **Each claim type declares its verification criteria** and what invalidates them. A claim type with no criteria can reach supported, never verified. Three distinctions follow:
   - Confirming a declaration is not verifying it: a user-confirmed lawful basis is not thereby legally valid.
   - Runtime communication with a host does not show which data was sent.
   - User confirmation alone may not verify a technical claim.
4. **Invalidation follows dependencies, not only files.** Verification is invalidated by changes to whatever the claim depends on: code, dependencies, configuration, infrastructure or business context.
5. **Contradictions are kept.** A contradiction requires the same subject, overlapping scope (snapshot, environment, observation window and coverage) and incompatible values. Both claims and their evidence are kept. A negative claim needs an explicit coverage statement, because absence from a trace is not evidence of absence.
6. **Confidence is ordinal and evidence-derived.** It weighs quality, relevance, independence and verification coverage. Evidence counts as independent only when it traces to different underlying sources. A model's own probability is stored for analysis and never used to decide. The scale is set in "Verification and evidence: methods and per-requirement results".
7. **"Unknown" is never a claim's standing.** It is a requirement result, or an explicit open question. An open question starts a bounded investigation: query the model, inspect code, run engines, use runtime data where available, then ask the user. It ends either as claims with evidence, or still unknown, with a record of what was tried. The loop itself is designed in the AI reasoning ticket.
8. **Applicability is separate from results.** Whether a requirement applies is decided apart from its result: satisfied, violated, needs review or unknown.

## Considered options

The brief's single six-value status was rejected. It cannot represent a user-declared claim that code later verifies, or a claim with evidence from several origins. A numeric model-reported confidence was rejected because it is not calibrated and is unstable from run to run.
