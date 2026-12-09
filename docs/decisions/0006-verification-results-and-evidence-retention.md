---
status: accepted
date: 2026-12-09
decided-by: the user, in "Verification and evidence: methods and per-requirement results" (#48), three rounds
---

# Verification: what each method establishes, five combinators, and evidence kept as locators plus verification records

The full design is `docs/knowledge/verification.md`.

## Decision

1. **Each method establishes only what section 1 of the design says.** Joern shows a flow is possible under its analysis model, at recorded coverage. Runtime evidence never shows absence or data content. Confirmation never shows correctness. AI never verifies.
2. **Negative and universal claims are verifiable only over finite, fully parsed scopes with exhaustive detectors.** Claims over dataflow stop at supported, with coverage. "All discovered paths" is never reported as "all paths".
3. **Requirement logic uses five combinators** (`check`, `all_of`, `any_of`, `when`, `unless`) with defined propagation of not applicable, exempt, unknown and needs review. No general rule language. Applicability is evaluated separately from the result. Exhaustive truth-table tests are required.
4. **Confidence has three levels, derived from evidence.** It uses each claim type's authoritative evidence and caps, with corroboration only where a claim type opts in. Caps and unresolved contradictions always win. Confidence never replaces verification criteria.
5. **Four kinds of human decision**: confirmation, judgement, risk acceptance, manual technical verification. Risk acceptance never changes a result. Manual verification applies only to claim types that permit it.
6. **Evidence stores locators and hashes; every standing change leaves a verification record** with a normalised, redacted statement of what was established. Old reports stay explainable after their sources are gone, without copying code or personal values.
7. **One minimisation rule covers everything persisted or exported**: traces, tool outputs, caches, logs and reports. Each has a default retention.

## Considered options

- **Storing code and document snippets as evidence.** Rejected: it copies source and possibly personal data into the store.
- **Locators and hashes alone.** Rejected: an old report becomes unexplainable once its source is gone.
- **A full rule language (Rego through Regorus).** Deferred: it is two-valued, so "unknown" and "needs review" would have to be encoded on top, and five combinators cover the PoC. It stays an option for user-authored checks.
- **A "partial" result value.** Rejected: the check-level values show what is partial.
- **Counting independent sources for confidence.** Rejected: two weak sources are not stronger than one authoritative one.
- **Barring negative claims from verified altogether.** Rejected: bounded, exhaustively checkable absences are verifiable.
