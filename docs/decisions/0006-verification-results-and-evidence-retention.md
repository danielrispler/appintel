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

## Amended by decision 0014 (2026-12-10)

Made in "Verification semantics and knowledge-model corrections" (#82). Details: `docs/knowledge/verification.md` §2, §3, §5 and §7.
- **Coverage-qualified results (point 2).** A check over a bounded, enumerated inventory may be satisfied or violated, always stated with the inventory's coverage. A check over paths or absence is violated when an instance is found, and needs review otherwise while coverage is incomplete. An empty inventory counts as an absence claim. No "partial" value is added: the rejection above stands.
- **Coverage is part of the result.** A result is (value, coverage), plus any contradictions. The export requires coverage, renderers print it with the value, and diffs compare both.
- **Conditions (point 3)** are their own type: true, false, unknown, needs review. Leaves are named Rust functions. The connectives are Kleene's strong three-valued `and`, `or` and `not`, with unknown ranked before needs review.
- **`when` and `unless` are redefined** so that nesting order never decides a value:
  - `when(c1, when(c2, b))` = `when(c1 ∧ c2, b)`;
  - `unless(e1, unless(e2, b))` = `unless(e1 ∨ e2, b)`;
  - `when` and `unless` commute.

  Exempt outranks not applicable everywhere. The applicability outcome is a defined table over conditions and exceptions.
- **Pack lint.** `when` and `unless` never appear inside an `any_of` subtree. Under this lint, `when(unknown, satisfied)` = satisfied is sound and kept.
- **One doubt order everywhere** (owner's decision). Unknown ranks before needs review in every combinator and connective. So `any_of` changes from satisfied, needs review, unknown, violated to **satisfied, unknown, needs review, violated**. Unknown can be resolved by more information, which is sought before a person is asked.
- **Judgement (point 5)** settles a check as satisfied or violated, or a condition as true or false. Which decisions count is set by "Security corrections from the review" (#85).
- **Standing to result** and **a labelling rule for ground truth at incomplete coverage** were added (§3.7, §3.8).
- **Results are per facet.** The GDPR pack's "combined result" is deleted.

**Revised the same day after the formal review of #82:**
- **Coverage is kept per child** and the deciding children are named (`decided_by`). Diffs also compare contradiction identities (§3.2, §7).
- **Leaves are factual, declaration or judgement leaves** (§3.4).
  - A declaration never makes a factual leaf false.
  - Only the applicability tree sets applicability.
  - A neutral facet leaves its sibling facets evaluable (§3.3).
- **Inventory checks range over an unfiltered base inventory** and evaluate eligibility per item. The empty and all-ineligible cases are defined once (§3.6).
- **Contradictions** are classified after each side's own support is derived (§3.7).
- **The labelling rule keeps three records apart:** constructed truth, admissible automated output and detection recall. Completeness claims are scored against evidence (§3.8).

**Final review round (2026-12-10):**
- **`limited_by`** names every non-deciding child with incomplete coverage, and renderers show it with the value (§3.2).
- **The `any_of` lint also covers checks with per-item eligibility.** They contain a guard for each item, so they never appear inside an `any_of` subtree (§3.3).
- **Factual leaves need authoritative evidence in either polarity** (§3.4).
- **Contradiction needs both sides independently supported** (§3.7).
- **The reference evaluator also uses each found item's evidence and standing,** so an unconfirmed quotation admits unknown (§3.8).
- **Revoking a decision record's approval** re-evaluates everything that relied on it (§5).

**Closure (2026-12-10):**
- **The `any_of` lint is now one uniform rule:** within an `any_of` subtree, no node may yield a neutral value. This rules out `when`, `unless` and any check that can return not applicable or exempt.
- **Checks declare whether they can return a neutral value,** and the lint enforces the rule from that declaration. This subsumes the earlier eligibility ban (§3.3).
- **Location authority is withdrawn from declarations** (§3.4).
