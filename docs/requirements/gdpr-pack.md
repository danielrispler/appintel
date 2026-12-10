---
status: accepted
date: 2026-12-09
ticket: "GDPR pack: requirement representation and applicability" (#20)
decision: 0007
legal-review: none. Unreviewed draft: the applicability conditions, classes and coverage notes are our reading, not a qualified professional's.
---

# The GDPR pack

The GDPR is the first consumer of the general knowledge model (decision 0005). It is evaluated with the decided semantics (decision 0006). Legal points were checked against the official text of Regulation (EU) 2016/679: the Publications Office XHTML, CELEX 32016R0679. Only the Official Journal text is authentic.

**AppIntel never states a legal conclusion on its own and never claims compliance.** Until a qualified privacy professional has reviewed this pack, every report labels it an **unreviewed draft**. AI review can serve as a labelled pre-check, but never as the review.

## 1. What a requirement is

A **requirement** is an independently evaluable legal obligation. It may cite several provisions. Its conditions and exceptions are combinator nodes, not separate requirements.

| Field | Content |
|---|---|
| id, version | Stable id; pack semver plus content hash |
| provisions | ELI and CELEX references for every provision used, plus related recitals as context only |
| text | The official text, quoted (CC BY 4.0, attributed) |
| covers, excludes | Exactly which parts of the cited provisions are evaluated, and which are not (section 4) |
| applicability | Expression tree (decision 0006) over declarations and model facts |
| facets | Technical, documentation and legal expression trees (section 2) |
| claim types needed | They become mandatory coverage for investigations (section 5) |
| measures | Non-binding technical or organisational suggestions, each with its source: EDPB, CNIL or ours |
| acceptance-criterion templates | One per check; instantiated on the application's entities (section 6) |
| human decisions allowed | Which of confirmation, judgement and risk acceptance apply (decision 0006) |
| guidance references | EDPB and CNIL documents, cited, not copied |
| DPV tags | For interoperability |
| authored by, reviewed by | Review state shown in reports |

Format: YAML validated by a JSON Schema, embedded at build time. Checks are named Rust functions.

## 2. Facets: technical findings stay visible under legal uncertainty

Each requirement's assessment is split into three facets. Each is evaluated with the existing values and combinators. **Each facet is evaluated on its own in the PoC acceptance criteria** (#18). Legal uncertainty never hides a technical gap.

| Facet | Contains | An automated run can reach | Shown as |
|---|---|---|---|
| Technical | Checks over code, configuration and runtime | Satisfied or violated over a bounded inventory, qualified by its coverage. For path and absence obligations: violated when an instance is found, otherwise needs review at incomplete coverage. Unknown when a needed claim is only proposed. Never without coverage (`docs/knowledge/verification.md` §3.6) | met / not met / needs review / unknown, each with its coverage |
| Documentation | Checks that a declaration exists: lawful basis, role, agreement, transfer mechanism, process | satisfied, or **unknown with an open question raised**. Never violated | recorded / missing (question raised) |
| Legal | Judgement conditions | needs review, or a recorded judgement | needs legal review / judged by <person> |

- **No automated legal conclusion.** A missing declaration is a documentation gap or an open legal question, never a violation. For example, a transfer outside the EEA with no recorded mechanism is "documentation missing, question raised", not "unlawful transfer".
- **What reports lead with:** the facets, the recommended actions (from measures and guidance) and the acceptance criteria.
- **No value combines the facets.** Reports, diffs and evaluation scoring are per facet.

> **Changed 2026-12-10 (decision 0014, #82).** The technical row said "satisfied, violated, needs review, unknown, always with coverage", which conflicted with `verification.md` §2. It now follows the two obligation shapes in `verification.md` §3.6. The "combined result" was never defined and is deleted.

## 3. Applicability

- **Scope is declared.** Territorial and material scope (Articles 2 and 3) is declared.
- **Roles are claims about a processing activity,** not about the organisation: controller, joint controller (Art. 26), processor or sub-processor. A provider may be a processor in one activity and an independent controller in another.
- **Recipients are not all processors.** "Recipient" (Art. 4(9)) includes processors (Art. 4(8)) and third parties (Art. 4(10)). Article 28 applies only to recipients acting as processors in that activity.
- **Missing information is preserved as uncertainty.** A missing declaration makes applicability unknown and raises a follow-up question; nothing is assumed.
- **Exemptions are `unless` nodes.** An example is Art. 30(5), which itself has exceptions.
- **A processing activity** (`gdpr:processing_activity`) groups core flows and business processes by purpose, as decided in 0005.

## 4. The PoC slice: 13 requirements, with what each covers and excludes

The PoC evaluates five of them (decision 0014): 3, 6, 9, 12 and 13. Their checks are classified in §4.2. The other eight stay authored here for later.

Facets: T = technical, D = documentation, L = legal.

| # | Requirement | Facets | Covers | Excludes |
|---|---|---|---|---|
| 1 | Art. 5(1)(c) data minimisation | T D L | Personal-data fields collected compared with the declared purposes of their processing activities. Personal data written to logs and telemetry: categories, sink, retention | Whether each field is necessary (L, judgement); the other principles in 5(1); accountability in 5(2) |
| 2 | Art. 25(2) data protection by default | T L | Default collection of optional fields; default storage period; default accessibility, so personal data is not made accessible without the individual's intervention to an indefinite number of people (for example, public-by-default profiles) | Art. 25(1), used only as guidance in task analysis; certification in 25(3) |
| 3 | Art. 5(1)(e) storage limitation | T D L | A retention or deletion mechanism per datastore holding personal data; declared retention periods | Whether the periods are adequate (L); Art. 89 archiving and research grounds (declared only) |
| 4 | Art. 6(1) lawfulness | D L | A lawful basis recorded per processing activity | The basis's validity, including legitimate-interest balancing (L); consent conditions in Art. 7; compatibility in 6(4) |
| 5 | Art. 9 special categories | T D L | Detection of special-category data (9(1)); a 9(2) condition recorded per activity | The condition's validity (L); Member State conditions in 9(4); Art. 10 |
| 6 | Art. 13(1)(e) and (f), 14(1)(e) and (f) transparency about recipients and transfers | T D | Recipients and intended third-country transfers stated in the supplied privacy notice, compared with the recipients and destinations observed. The notice may name a recipient or a category of recipients (Art. 13(1)(e)). A category is matched through the provider catalogue's categories, and a category-only match is needs review, never violated (§4.2) | All other notice contents; timing and form (Art. 12) |
| 7 | Art. 15 right of access | T D | A technical path that retrieves the subject's data across every datastore holding it, or a recorded manual or organisational process. "No endpoint found" is a technical result at stated coverage, never a violation | The information items in 15(1)(a) to (h); copy format in 15(3); 15(4); time limits in Art. 12(3) |
| 8 | Art. 20 right to data portability | T D | Export of data the subject provided, in a structured, machine-readable format, only where 20(1)(a) (consent or contract) and (b) (automated means) hold, unless the 20(3) exclusion applies | Direct transmission in 20(2); the rights of others in 20(4) |
| 9 | Art. 17 right to erasure | T D L | Erasure reaching every datastore and processor that holds the subject's data, unless a 17(3) exception is recorded or judged | Which 17(1) ground applies in a case (L); informing other controllers in 17(2); notifying recipients in Art. 19 |
| 10 | Art. 28(1) and (3) processors | D L | Each recipient acting as a processor in an activity has a recorded agreement | Whether guarantees are sufficient (L); sub-processor authorisation in 28(2) and (4); processor-side obligations |
| 11 | Art. 30(1) records of processing | D | A draft record of processing generated from the model, with 30(1)(a) to (g) filled where known and gaps listed; the 30(5) exemption and its exceptions | **Processors' records in Art. 30(2)**; written form in 30(3); providing the record to the authority in 30(4) |
| 12 | Art. 32(1) security of processing | T L | Technical signals only: transport encryption to external destinations, encryption at rest where configured or declared, access control on endpoints handling personal data, personal data in logs | Resilience, restore and testing processes in 32(1)(b) to (d); the risk assessment in 32(2) (L); staff in 32(4) |
| 13 | Arts. 44 to 46 and 49 international transfers | T D L | Every flow or recipient with a destination outside the EEA, under section 4.1, has an applicable adequacy decision with its conditions met, a recorded safeguard (Art. 46 or 47), or a recorded derogation (Art. 49(1)) | Transfer impact assessments and supplementary measures (L); onward transfers beyond recorded sub-processors; Art. 48 |

Art. 35 (impact assessment) is not evaluated in the PoC. Its indicators, such as special categories at scale or systematic monitoring, stay in the knowledge model as facts.

### 4.1 International transfers: what is known and what is not

Four separate facts, each a claim with its own origin and standing:

| Fact | Source | Note |
|---|---|---|
| Endpoint or server location | Declaration, provider catalogue, configuration (for example, a region setting) | **A European endpoint does not establish that no transfer occurs** |
| Actual processing and storage locations | Declaration, provider catalogue | Often unknown; kept unknown |
| Recipient identity and jurisdiction | Package and host mapped to a third party; legal seat from the catalogue or a declaration | |
| Sub-processors and remote access from other jurisdictions | Declaration, provider catalogue | Usually needs a documentation question |

- **No IP geolocation, ever.** CDNs and anycast make it unreliable.
- **Every provider catalogue entry carries provenance, freshness and limitations:** source, date retrieved, what it does not say. A stale entry makes dependent results needs review.
- **Every adequacy decision entry carries more than a country.** It holds the decision reference, its date, and **its conditions and scope**: an organisational, sectoral or certification condition, for example a decision that covers only certified organisations or only organisations under a named national law.
- **The condition is evaluated against recipient facts.** An unknown recipient fact makes the documentation facet unknown, with a question.
- **Contents are limited to what the test applications need.** The table and catalogue are dated data in the pack, holding only entries for the providers the test applications use. No general catalogue is built.

### 4.2 The five PoC requirements: the shape of each check

> **Added 2026-12-10 (decision 0014, #82).** This section applies the two obligation shapes in `docs/knowledge/verification.md` §3.6. Every result carries its coverage. An empty inventory follows the path or absence rule. A needed claim that is only proposed makes its item unknown, with a question (`verification.md` §3.7).

| Req | Check | Facet | Shape: ranges over | Satisfied when | Violated when | Otherwise |
|---|---|---|---|---|---|---|
| 9 | Erasure reaches each datastore holding the subject's data | T | Inventory: datastores and containers holding the data subject's personal data | Every item found has a deletion or anonymisation operation reachable from an erasure trigger | For some item, every operation on it is resolved, including schema cascades, and none deletes or anonymises | Needs review: an item not reached while some of its operations are unresolved (raw or dynamic queries) |
| 9 | Erasure reaches each recipient holding the subject's data | T | Inventory: recipients receiving the subject's data | Every item has an operation-level deletion call to it | Never automatically: erasure at a recipient can happen outside code | Needs review |
| 9 | Erasure process recorded where no technical path was found | D | Inventory: the items of the two checks above that are not satisfied | Each has a recorded process | Never (documentation, §2) | Unknown, with a question |
| 9 | A 17(3) exception holds | L | Condition, under `unless` around the whole facet | | | Needs review until judged |
| 12 | Transport encryption to external destinations | T | Path: every discovered path to an external host | Only at complete coverage; never for dataflow in the PoC | A discovered path uses plaintext transport, or disables certificate verification | Needs review, with the discovered paths and the gap |
| 12 | Encryption at rest where configured or declared | T | Inventory: datastores holding personal data | Every item has encryption at rest configured, or a declared measure | Never automatically: it may be a provider default | Unknown, with a question |
| 12 | Access control on endpoints handling personal data | T | Inventory: endpoints whose handlers are found to read or write personal data | Every item has an authentication or authorisation guard in its resolved middleware chain | Never automatically: a public endpoint such as sign-up is legitimate | Needs review for each unguarded endpoint |
| 12 | No personal data in logs | T | Absence: personal-data fields reaching log or telemetry sinks | Only at complete coverage; never for dataflow in the PoC | A discovered path carries a personal-data field to a log or telemetry sink | Needs review |
| 13 | Every recipient outside the EEA has a basis for the transfer | T (adequacy, from pack data) and D (recorded safeguard or derogation) | Inventory: recipients found whose destination, processing location or jurisdiction is outside the EEA (§4.1) | Every item is covered by an adequacy decision whose conditions its facts meet, or has a recorded Art. 46 or 47 safeguard or Art. 49(1) derogation | Never: a missing mechanism is a documentation gap (§2) | Unknown, with a question. An item whose location is unknown is unknown |
| 6 | Every recipient found is stated in the notice | T and D | Inventory: recipients found in code and declarations | Every item is named in the notice, by a claim at supported or better | For some item, its name, its aliases and its catalogue categories appear nowhere in the supplied notice. This is a deterministic search over one finite document version | Needs review when only a matching category is named (Art. 13(1)(e) allows categories; whether the category suffices is judgement). Unknown while the naming claim is only proposed |
| 6 | Every intended transfer found is stated in the notice | T and D | Inventory: recipients found outside the EEA | Every item's transfer is stated, by a claim at supported or better | As above: the recipient appears nowhere in the notice | Needs review or unknown, as above |
| 3 | A retention or deletion mechanism per datastore holding personal data | T | Inventory: datastores holding personal data | Every item has a mechanism: a TTL or lifecycle setting, or a scheduled deletion operation on it | Never automatically: a mechanism may live outside the analysed repositories | Needs review, with a question |
| 3 | A declared retention period per datastore or category | D | Inventory: the same datastores | Every item has a declared period | Never (§2) | Unknown, with a question |

- **"Never automatically" means no automated run reports violated for that check.** Violated needs the item's failure to be established, and these checks cannot establish it from code and configuration. The four such technical checks are:
  - requirement 9, erasure at recipients;
  - requirement 12, encryption at rest;
  - requirement 12, access control;
  - requirement 3, retention mechanism.

  Their worst automated values are needs review or unknown. Ground truth for "Evaluation design corrections for the revised scope" (#83) labels them accordingly: where the constructed truth is a failure, the expected automated output is needs review or unknown, as in the table, and never violated (`verification.md` §3.8). This was confirmed by the owner on 2026-12-10.
- **Requirement 6 depends on confirmation.** A claim that the notice names a recipient, its category or a transfer comes from an AI extraction with a quote. It stays proposed (`docs/knowledge/business-context.md` §6) until a person confirms it or a relevance check that the claim type defines passes. Until then the item is unknown, with a question that shows the quote. Only the violated case, where the recipient appears nowhere in the notice, needs no confirmation, because it rests on a deterministic search.
- **Legal facets** of all five stay needs review until a person records a judgement.
- **The coverage of an inventory** names the inventory's query, the items found and what was not examined (`verification.md` §3.6). For requirement 6 it also names the supplied documents searched.
- **Every recipient-category match** uses categories recorded in the provider catalogue (§4.1), so each catalogue entry also carries the recipient categories it belongs to.

## 5. Coverage: the pack adds to the core and never restricts it

- The claim types each requirement needs become mandatory coverage for the investigations.
- The understanding objectives (architecture, business processes, data inventory) run regardless of any pack.
- A pack only adds coverage.

## 6. Implementation guidance and acceptance criteria

No separate engine is involved.

- **Acceptance criteria are deterministic.** Each check has an acceptance-criterion template, instantiated on the application's entities. Example: "erasure reaches `orders-db.customer`, `crm-sync` and `mail-provider`; met when a deletion hop claim exists for each".
- **Guidance is proposed by the model.** The existing "Explain finding" objective and task analysis write application-specific guidance as proposals, citing the requirement's measures and the guidance references.
- **Guidance before coding is plan-scoped.** Task analysis works on a plan as well as on observed knowledge (section 7).

## 7. Planned changes: a plan as a scope

Task analysis must reason about entities, integrations, flows and infrastructure that do not exist yet. No new machinery is needed. A plan is one more scope dimension and one more optional part of the basis.

- **A plan is an input unit, versioned by content,** like a business-context declaration. Its claims have origin user declaration (from the task text the user gave) or AI inference (proposed). They are scoped to the plan.
- **Plan-scoped claims are never part of observed knowledge.** They are visible only in a basis that includes the plan. A planned entity gets an ordinary natural key, for example `service:shop/loyalty`.
- **Task analysis** evaluates the requirements on the basis of code state, context, observations and the plan. It instantiates acceptance criteria on the planned entities and stores them with the plan.
- **Change verification afterwards** evaluates the actual change against those criteria, and reports three groups:
  - **planned and found**, matched by natural key or a continuity link;
  - **planned but not found**;
  - **found but not planned**.
- **Retention:** plans expire like working states unless the user keeps them.

This adds no new standing value. "Planned" is a scope, not a degree of truth.

## 8. Design now, PoC, later

| Item | Now | PoC | Later |
|---|---|---|---|
| Requirement records with covers and excludes, facets, measures, templates | yes | 5 of the 13 evaluated (decision 0014) | wider GDPR coverage, other packs |
| Roles per processing activity | yes | declared, or unknown | proposals inferred with evidence |
| Transfer facts, dated catalogue and adequacy table with conditions | yes | entries for the test applications' providers | maintained feed |
| Plan scope for task analysis | yes | yes | delivery over MCP |
| Professional legal review | process defined | "unreviewed draft" label | |

Evaluation: engineering accuracy (technical facets, model accuracy) is evaluated without legal review. Legal accuracy is evaluated only after the professional review (decision 0012).
