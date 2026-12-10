---
status: accepted
date: 2026-12-09
decided-by: the user, in "GDPR pack: requirement representation and applicability" (#20), three rounds
---

# GDPR pack: independently evaluable obligations, three facets, no automated legal conclusions, plans as a scope

The full design is `docs/requirements/gdpr-pack.md`.

## Decision

1. **A requirement is an independently evaluable obligation.** It cites one or more provisions, and its conditions and exceptions are combinator nodes. Each requirement states exactly what it **covers and excludes**.
2. **Assessment has three facets: technical, documentation and legal.** They use the existing result values and combinators (decision 0006), and each is evaluated independently.
   - Documentation gaps are unknown with an open question, never a violation.
   - The legal facet is needs review until a person records a judgement.
   - AppIntel never states a legal conclusion on its own.
3. **Obligations are kept apart from measures.** Measures are non-binding suggestions with sources. Acceptance criteria are instantiated deterministically from per-check templates. Guidance is written by the existing investigation objectives. There is no separate guidance engine.
4. **Roles are claims per processing activity.** Not every recipient is a processor. Missing information keeps applicability unknown.
5. **PoC slice: 13 requirements.** They cover Arts. 5(1)(c), 25(2), 5(1)(e), 6(1), 9, 13/14 (recipients and transfers), 15, 20, 17, 28, 30(1), 32(1), and 44 to 46 with 49. Art. 25(1) is guidance only. Art. 35 is not evaluated. ePrivacy is out of the PoC, but tracking and cookie observations stay in the model.
6. **International transfers distinguish four facts:** endpoint location, processing and storage locations, recipient jurisdiction, and sub-processors and remote access.
   - IP geolocation is never used.
   - Catalogue entries carry provenance, freshness and limits.
   - Adequacy entries carry their conditions and scope.
   - Unknowns stay unknown.
7. **A plan is a scope.** Task analysis reasons over planned entities as plan-scoped claims. They are never mixed into observed knowledge. Change verification later checks the actual change against the plan's acceptance criteria.
8. **The pack is an unreviewed draft until a qualified privacy professional reviews it.** Engineering evaluation does not wait for that review; legal-accuracy evaluation does.

## Considered options

- **One requirement per article or per paragraph.** Rejected: paragraphs mix obligations, and obligations span articles.
- **New result types for technical and legal status.** Rejected: facets over the existing values carry the distinction with no new semantics.
- **"Needs review" as the single automated outcome.** Rejected: it hides concrete technical gaps.
- **A "planned" standing.** Rejected: a plan is about scope, not about how well a claim is established.
- **Evaluating Art. 25(1) and Art. 35.** Rejected for the PoC: both are judgement throughout, and evaluating them yields nothing measurable.

## Amended by decision 0014 (2026-12-10)

**The PoC slice narrows to five requirements**, evaluated in depth with their facets:
- 9, Art. 17 erasure;
- 12, Art. 32(1) security signals;
- 13, Arts. 44 to 46 and 49 transfers;
- 6, Arts. 13 and 14 recipients;
- 3, Art. 5(1)(e) storage limitation.

The other eight stay authored in `docs/requirements/gdpr-pack.md` for later.

**Corrections pending** in "Verification semantics and knowledge-model corrections" (#82) and "Evaluation design corrections for the revised scope" (#83):
- this pack's "satisfied … always with coverage" conflicts with `verification.md` §43;
- "combined result" is undefined and will be removed;
- Req 6 must accept categories of recipients;
- the provider catalogue must not be scoped to the test applications.

**Resolved in #82 (2026-12-10).** Details: `docs/requirements/gdpr-pack.md` §2, §4 and §4.2.
- The technical facet follows the two obligation shapes in `docs/knowledge/verification.md` §3.6. Over a bounded inventory it may be satisfied or violated, with the inventory's coverage. Over paths or absence it is violated when an instance is found, and otherwise needs review while coverage is incomplete.
- The "combined result" is deleted. Reports, diffs and scoring are per facet.
- Req 6 accepts a category of recipients (Art. 13(1)(e)), matched through the catalogue's categories. A category-only match is needs review, never violated.
- Each check of the five PoC requirements is classified by shape in §4.2.

The catalogue's scope stays with #83.

**Revised the same day after the formal review of #82:**
- **Each check in §4.2 belongs to exactly one facet.**
  - Requirement 6 has two technical rows and one documentation row.
  - Requirement 13's technical row establishes transfer status. Its documentation row covers the recorded basis for transfers that adequacy does not cover.
  - Location eligibility is evaluated for every recipient before aggregation.
- **Requirement 6 is never violated automatically.** A failed wording search gives needs review.
- **Requirement 9 needs subject-targeted deletion** reachable from the erasure trigger.
  - Its processor row ranges over processors that hold the subject's data.
  - A deletion that is resolved but unreachable gives needs review.
  - The 17(3) exception is a declaration leaf in the applicability tree.
- **Legal facets** exist for requirements 3, 9, 12 and 13 only.

**Final review round (2026-12-10):**
- **Requirement 9.**
  - The processor row requires the processor role in this activity.
  - The documentation row ranges over the full base inventories, and its items are satisfied by a technical path or a recorded process.
  - The acceptance template requires a subject-targeted deletion that is reachable from the erasure trigger.
- **Requirement 13.** §4.1 now matches §4.2: an unknown recipient fact gives unknown, unless a basis is recorded anyway.
- **Requirement 12, access control.** The row keeps its full-inventory verdict and adds the guard result over confirmed personal-data endpoints, with counts.
- **No per-item-eligibility check appears inside an `any_of` subtree.**

**Closure (2026-12-10):**
- §4.1: only the catalogue, or other non-declaration evidence, is authoritative for a recipient's processing location. A declared location alone leaves it unknown and is shown beside it.
- §4.2: the `any_of` ban rests on the uniform no-neutral rule.
