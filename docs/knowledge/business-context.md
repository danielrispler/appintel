---
status: accepted
date: 2026-12-09
ticket: "Business context intake: channels, declarations format and follow-up questions" (#57)
decision: 0011
---

# Business context intake

How business context enters the model, how it is approved, and how changes to it are evaluated. It reuses existing mechanisms:
- origins, standing and contradictions (0002);
- the basis, scopes and read-set invalidation (0004, 0005);
- confirmation (0006);
- plan-style scopes (0007);
- trusted configuration (0008).

**Principle: discover first, ask only what discovery cannot answer.**

## 1. What business context carries

| Layer | Facts |
|---|---|
| System | System name; which repositories form it; environments; deployment regions; datastore locations |
| Business | Processes, actors and triggers, including manual and back-office steps not in code; purposes |
| GDPR scope | Operator, establishment, EU targeting (Arts. 2 and 3); headcount and the Art. 30(5) exceptions |
| Processing activities | Purpose, data subjects, categories, lawful basis, Art. 9 condition, role |
| Recipients | Agreement recorded or not, with a reference; location; sub-processors; transfer mechanism |
| Retention | Period per datastore or category |
| Documents | Privacy notice; optional records of processing and agreement list, by path and hash |
| Declared measures | Measures not visible in code, such as encryption at rest |

- **Only the system name and the repositories are required.** Anything missing becomes unknown plus a question (0007).

## 2. Three files, three meanings

| File | Holds | Written by |
|---|---|---|
| **Declarations file** (`context.yaml`) | What the user declares, and nothing else | The user, or AppIntel when the user accepts a group of proposals (section 4) |
| **Proposals file** (`context.proposed.yaml`) | Discovered and inferred candidates for declarations: the skeleton, extractions from the free-form description, stubs for open questions. Each carries its evidence | AppIntel |
| **Free-form description** and **documents** | The user's prose, the privacy notice, agreement lists | The user |

- **The declarations file is authoritative for what was declared, not for application knowledge.** A declaration becomes a claim with origin user declaration, beside the claims from code and runtime.
- **A declaration never overwrites technical evidence.** If it contradicts an observation (for example "no data leaves the EU" against an observed flow to a US host), both claims stand and the contradiction is reported (0002):
  - the technical facet follows the technical evidence;
  - the documentation facet shows "declared", flagged as contradicted. The flag is part of the result and cannot be dropped (`docs/knowledge/verification.md` §3.7).
- **Discovered and inferred information stays distinguishable.** It lives in the model as claims with their own origin, and in the proposals file. It enters the declarations file only through the user.
- **Format:** YAML with a JSON Schema.
  - References use natural keys (0005) or display names; an unresolved name becomes a question.
  - Fields use an enum where the law gives one, for example lawful basis 6(1)(a) to (f).

## 3. Onboarding with low friction

1. **A deterministic-only run writes the skeleton** into the proposals file. It is pre-filled with:
   - the discovered datastores, third parties and entry points;
   - proposed processing activities and recipients;
   - evidence for each entry.
2. **If the user supplies a free-form description,** the existing business-context objective reads it. It proposes claims and adds them to the proposals file. Each claim has two evidence items:
   - the passage, with origin **documented** (a document locator and quote hash);
   - the interpretation that the passage means the claim, with origin **AI inference**.

   Such a claim follows the quotation rule in section 6: it stays proposed until its relevance is checked. It can support understanding objectives at its earned standing. It never satisfies a documentation facet.

   > **Changed 2026-12-10 (decision 0014, #82).** This step gave such claims the origin "documented with AI interpretation". That is not an origin (decision 0002 has five, one per evidence item), so the passage and the interpretation are now two evidence items.
3. **The user accepts proposals in groups,** for example "all recipients" or "all retention entries". `appintel context accept <group>` copies an accepted group into the declarations file. The user edits whatever is wrong. There is no item-by-item approval.
4. **The user approves the resulting version once** (section 5).

## 4. Questions

- Questions are raised by:
  - investigations;
  - documentation-facet gaps;
  - task analysis, for plans.
- **They are batched at the end of a run and never block it.**
- **Ordering:**
  1. risk first (special categories, transfers, children's data);
  2. then development impact (blocking a planned task);
  3. then blocked decisions;
  4. then the number of dependent requirements.
- **Ten per run is a configurable default,** not a limit in the design. The rest stay listed.
- **Answers are typed:** enum, entity reference, period, or yes/no with a reference. They arrive as stubs in the proposals file and follow the same accept-and-approve path.

## 5. Approved versions and proposed changes

- **The problem.** An unapproved edit to the declarations file could suppress applicable requirements or hide documentation gaps. Git authorship is not business approval.
- **Context versions are already content-hashed** per declaration item (0005).
- **Every ingest stores the declaration items' content,** after redaction, keyed by item hash, together with the version's list of item hashes. A hash alone cannot rebuild a version whose file has since been edited, so this is what makes an approved version recoverable. A version's manifest and items are pinned while its hash is approved in trusted configuration, or while a kept result references it (`docs/knowledge/verification.md` §6.3).
- **An approved version is one hash, recorded in trusted configuration** (0008) by the user. AppIntel prints the exact line to add and never writes it. Approving a version confirms every declaration in it at once: a grouped confirmation (0006), recorded with the approver and time.
- **An approved hash whose content AppIntel does not hold means no approved version.** This covers a hash that was never ingested and stored content that is missing, for example after the store was reset. Reports state it in those words, naming the hash. They give the cause where AppIntel can tell it; otherwise they say "approved content unavailable; cause unknown". Results are as before the first approval (below). AppIntel never guesses the content.
- **Every change since the approved version is a proposed context change.** Changes made by hand, by accepting a group, or by a pull request all count.
- **Proposed changes are evaluated as a separate scope,** exactly as a plan is (0007):
  - **official results** use the approved version;
  - **an impact section** shows what would change under approved plus proposed: which requirements' applicability, which facet values, and which questions would close.
- **Change verification** lists proposed context changes as their own group, with that impact.
- **Before the first approval,** the approved version is empty. Official results show the documentation facets as unknown, with questions, and the impact section shows what the current declarations would settle. This is honest from the first run.
- **What this adds:** one setting in an existing trust mechanism, and one existing scope type. There is no new permission system.
- **The same rule now covers every human decision** (changed 2026-12-10, decision 0014, #85). Judgements, manual verifications, risk acceptances and confirmations are decision records that count only when their hash is in trusted configuration (`docs/architecture/threat-model.md` §3).
- **Team approval** (reviewers, CI, hosted mode) is future work. A CI job would read the approved hash from a variable that maintainers set.

> **Changed 2026-12-10 (decision 0014, #82).** Two rules were added. Declaration content is stored on every ingest, and is pinned while approved or referenced. An approved hash without stored content, whether never ingested or lost, is stated as no approved version. Before, the approved version's content was unrecoverable once the file changed.

## 6. Documents and quotations

- **An AI extracts statements from supplied documents,** each with a quoted span. For example: "the notice names Stripe as a recipient."
- **Two different checks apply:**
  - **Evidence existence**, deterministic: the quote exists in that document version and contains the entity's name or alias.
  - **Semantic relevance**: whether the passage means what the claim says. A quote saying "we do not share data with Stripe" also contains the name.
- **The existence check never establishes relevance.** A claim whose only non-AI check is quote existence stays **proposed**, flagged **evidence located**. The flag helps a person judge it, and it moves no standing.
- **Supported requires a relevance check by something other than the AI:**
  - a deterministic check the claim type defines, for example the name appearing as an entry in the notice's list of recipients; or
  - a person's confirmation of the passage's meaning.
- **Verified** still requires the claim type's criteria, such as a manual technical verification that the claim type permits (0006).
- **Results follow the standing rule** (`docs/knowledge/verification.md` §3.7). A proposed claim makes the dependent item unknown and raises a question, which shows the quote.
- **Reports show the quote,** so a reader can judge relevance directly.

> **Changed 2026-12-10 (decision 0014, #82).** This section let quote-only claims "reach at most supported". That contradicted decision 0002, rule 2, where supported needs a non-AI check of relevance as well as existence. Decision 0011, point 6, is superseded on this point.

## 7. Versioning and invalidation

- **Each declaration item is content-hashed.**
- **The context version (approved, or approved plus proposed) is part of the basis** (0005).
- **Investigations record which items they read** (0004). A change re-runs only what read the changed items.
- **The file may live in the repository or anywhere else.** Approval, not location, decides whether it counts.
