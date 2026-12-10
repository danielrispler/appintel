---
status: accepted
date: 2026-12-09
decided-by: the user, in "Business context intake" (#57), two rounds
---

# Business context: one declarations file, proposals kept apart, approved versions in trusted configuration, proposed changes evaluated as a scope

Details: `docs/knowledge/business-context.md`.

## Decision

1. **Discover first, ask only what discovery cannot answer.** Only the system name and the repositories are required.
2. **The declarations file holds what the user declared, and is authoritative only for that.**
   - Declarations never overwrite technical evidence. Contradictions are kept and reported.
   - Discovered and inferred candidates live in a separate proposals file and in the model, with their own origin.
3. **YAML with a JSON Schema,** using natural-key references and legal enums. A deterministic-only run generates the skeleton.
4. **Proposals are accepted in groups,** not item by item.
5. **An approved context version is one hash, recorded in trusted configuration by the user.**
   - Approving it is a grouped confirmation.
   - Any change since then is a proposed context change. It is evaluated as a separate scope, the way a plan is: official results use the approved version, and an impact section shows what the proposed changes would alter.
   - There is no new permission system.
6. **For document quotations, evidence existence and semantic relevance are separate.** A deterministic quote check establishes existence only, and such claims stay at supported unless a person confirms them.
7. **Questions are batched at the end of a run.** They are ordered by risk, development impact, blocked decisions and the number of dependent requirements. Ten per run is a configurable default.
8. **Each declaration is hashed** and read sets drive invalidation. The file may live anywhere; approval decides whether it counts.

## Considered options

- **Showing git authorship and the context diff only.** Rejected by the user: git authorship is not business approval.
- **Item-level approval state inside the file.** Rejected: one approved hash is simpler, and grouped confirmation is what users asked for.
- **An `appintel context approve` command.** Rejected: a coding agent can run a command. Approval goes through trusted configuration, which Claude Code gates (0008).
- **A team approval workflow in the PoC.** Deferred to CI and hosted mode.

## Amended by decision 0014 (2026-12-10)

Made in "Verification semantics and knowledge-model corrections" (#82). Details: `docs/knowledge/business-context.md` §3, §5 and §6.
- **Point 6 is superseded on one point.** Quote existence alone never makes a claim supported. A quote-only extraction stays proposed, flagged "evidence located". It becomes supported after a relevance check by something other than the AI, either a deterministic check the claim type defines or a person's confirmation. Verified is unchanged. The old wording, "stay at supported unless a person confirms them", contradicted decision 0002, rule 2.
- **Point 5, approved versions.** Every ingest stores the declaration items' content, so the approved version is recoverable from its hash. An approved hash that AppIntel never ingested means no approved version, stated as such. The trust rule for human decisions is in "Security corrections from the review" (#85).
- **Free-form descriptions** yield two evidence items, the passage (documented) and its interpretation (AI inference), instead of the origin "documented with AI interpretation".

**Revised the same day after the formal review of #82:**
- **An approved version's manifest and redacted items are pinned** while its hash is approved or a kept result references it.
- **An approved hash whose stored content is missing,** for whatever reason, is reported as no approved version, like a hash that was never ingested (`docs/knowledge/business-context.md` §5).

**Final review round (2026-12-10):** when AppIntel cannot tell why stored content is missing, the report says "approved content unavailable; cause unknown".
