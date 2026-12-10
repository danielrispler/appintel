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

## Amended by decision 0014 (2026-12-10)

Made in "Verification semantics and knowledge-model corrections" (#82). The rules above stand. These additions apply:
- **Standing to result.** Checks and condition leaves use claims at supported or better, and verified where the claim type or check requires it; a negative or universal claim needs verified. A proposed-only claim makes the dependent item unknown and raises an open question. A withdrawn claim is ignored. A contradiction's effect depends on the origins of its two sides:
  - technical against technical gives needs review;
  - a declaration or document against a technical observation: the technical facet follows the technical side, and the documentation facet reports the mismatch;
  - two statements against each other give unknown, with a question.

  Details: `docs/knowledge/verification.md` §3.7.
- **Derivation order.** Standing is re-derived whenever evidence, checks or dependencies change. The first that holds decides: withdrawn, contradicted, verified, supported, proposed (`docs/architecture/overview.md` §5).
- **Rule 2 applies to quotations.** A quote that merely exists does not make a claim supported. Rule 2 needs relevance as well, checked by something other than the AI (`docs/knowledge/business-context.md` §6).
- **One origin per evidence item.** A free-form description yields two evidence items: the passage (documented) and its interpretation (AI inference). There is no combined origin.

**Revised the same day after the formal review of #82:**
- **Two incompatible claims are contradicted only when both are supported or better on their own support,** which is derived without the contradiction. A proposed incompatible claim is a challenge: it stays proposed, raises an open question and changes no other standing.
- **The two sides are classified after their support is derived.** A side with any static or runtime support counts as technical, even when it also has stated evidence.
- **Applicability leaves:**
  - factual leaves follow the technical side;
  - declaration leaves follow the stated side;
  - both carry the contradiction.

  Details: `docs/knowledge/verification.md` §3.7.

**Final review round (2026-12-10):**
- **Factual leaves need authoritative evidence in either polarity.** A declaration settles a factual leaf only where the claim type names declarations as authoritative (`docs/knowledge/verification.md` §3.4).

**Closure (2026-12-10):**
- A declaration settles only declaration predicates.
- A recipient's processing location is a factual leaf. Only the catalogue, or other non-declaration evidence its claim type names, is authoritative for it, and a declared location alone leaves it unknown.
- This replaces the declaration authority for location added in the previous round (`docs/knowledge/verification.md` §3.4).
