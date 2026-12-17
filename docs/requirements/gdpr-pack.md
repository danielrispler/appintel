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

A direct SDK call that sends data names the package’s organisation when readable client options leave the endpoint at its default. A static public override names the organisation that owns the exact host in the catalogue. An unmapped public host gets the question “which organisation operates it?” A private or local host makes no third party. An unreadable endpoint names no organisation. The inventory lists those calls and their files and asks where unresolved calls send data. Only the selected organisation can supply a seat or advertised location. A client region counts for its package’s organisation only when the endpoint agrees.

An endpoint set only in the deployment environment through a variable the SDK reads itself is invisible to code analysis. Recipient coverage states this limit.

- **Location is a factual leaf** (`docs/knowledge/verification.md` §3.4). Only the provider catalogue, or other non-declaration evidence the claim type names, such as a region setting, is authoritative for a recipient's processing location. A declared location alone leaves the leaf unknown, and the report shows the declared value beside it (changed 2026-12-10, #82, final round).
- **No IP geolocation, ever.** CDNs and anycast make it unreliable.
- **Every provider catalogue entry carries provenance, freshness and limitations:** source, date retrieved, what it does not say. A stale entry makes dependent results needs review.
- **Every adequacy decision entry carries more than a country.** It holds the decision reference, its date, and **its conditions and scope**: an organisational, sectoral or certification condition, for example a decision that covers only certified organisations or only organisations under a named national law.
- **The condition is evaluated against recipient facts.** An unknown recipient fact makes that recipient's eligibility for the documentation row unknown. The item is then unknown, with a question, unless a safeguard or derogation is recorded anyway, which satisfies it (`when(unknown, satisfied)`, `docs/knowledge/verification.md` §3.3).
- **Contents are limited to what the PoC needs.** No general catalogue is built.
  - **The adequacy table** is dated data in the pack.
  - **The pack defines the catalogue's format,** and implementers fill it only for the development set's providers.
  - **For evaluation, each subject's catalogue is a frozen input** that M0 builds in the private evaluation repository. Every configuration receives the same one for a subject (`docs/evaluation/method.md` §3.5). Implementers never author it, never scope it to the subjects' providers, and never see it.
  - *Changed 2026-12-10 (decision 0014, #83).* This bullet said the catalogue would hold "only entries for the providers the test applications use". Implementers authoring that list would have leaked each subject's recipient inventory into the product (audit assessment §5).

### 4.2 The five PoC requirements: the shape of each check

> **Added 2026-12-10 (decision 0014, #82); revised the same day after the formal review.** This section applies the two obligation shapes in `docs/knowledge/verification.md` §3.6. Rules that hold for every row:
> - Every result carries its coverage.
> - Each check ranges over its unfiltered base inventory and evaluates eligibility per item. An item of unknown eligibility is never dropped: it is unknown unless its property holds anyway.
> - None of these checks may appear inside an `any_of` subtree, because each can return a neutral value (`verification.md` §3.3 lint).
> - An empty base inventory follows the path or absence rule.
> - A needed claim that is only proposed makes its item unknown, with a question (`verification.md` §3.7).
> - **Each row belongs to exactly one facet.** A facet's result is `all_of` over its rows. Technical and documentation outputs are never combined.

| Req | Check | Facet | Shape: base inventory; eligibility per item | Satisfied when | Violated when | Otherwise |
|---|---|---|---|---|---|---|
| 9 | Erasure reaches each datastore holding the subject's data | T | Inventory: datastores and containers found; eligible when they hold the data subject's personal data | Every eligible item has a deletion or anonymisation operation that targets the subject's records (selecting by the subject's identifier, directly or through a schema cascade) and is reachable from the erasure trigger | For some eligible item, extraction over the analysed repository is complete, every operation that could affect it is resolved, including schema cascades, and none deletes or anonymises the subject's records | Needs review in three cases: a subject-targeted deletion exists but is not reachable from the erasure trigger (it may be a manual process, which the D row asks about); the item is not reached while an operation or cascade that could affect it is unresolved, its ORM included; or the item is not reached and extraction is incomplete: a file was not parsed or was excluded. Coverage names the gap. A run from an older extractor is not evaluated until the repository is analysed again (#202). Unknown, with a question, when the trigger or the identifier a deletion is judged by is not declared. Database jobs and other services outside the repository are outside this check |
| 9 | Erasure reaches each processor holding the subject's data | T | Inventory: recipients found; eligible when the recipient acts as a processor in this processing activity (a role claim, §3), and receives and stores the subject's personal data, by a catalogue entry or a declaration | Every eligible item has a deletion call that targets the subject at that provider (it carries the subject's identifier there) and is reachable from the erasure trigger. A deletion that does not target the subject, such as a clean-up job, does not count | Never automatically: erasure at a processor can happen outside code | Needs review |
| 9 | An erasure route for every holder | D | Inventory: the base inventories of the two rows above, with the same per-item eligibility | Every eligible item has its technical row's item satisfied, or a recorded erasure process | Never (documentation, §2) | Unknown, with a question |
| 9 | A recorded 17(3) exception | Applicability | Declaration leaf `exception_recorded("17(3)")` under `unless` in the applicability tree (`verification.md` §3.4) | | | Its validity, and which 17(1) ground applies, are the legal facet: needs review until judged |
| 12 | Transport encryption to external destinations | T | Path: every discovered path to an external host | Only at complete coverage; never for dataflow in the PoC | A discovered path uses plaintext transport, or disables certificate verification | Needs review, with the discovered paths and the gap |
| 12 | Encryption at rest where configured or declared | T | Inventory: datastores found; eligible when they hold personal data | Every eligible item has encryption at rest configured, or a declared measure | Never automatically: it may be a provider default | Unknown, with a question |
| 12 | Access control on endpoints handling personal data | T | Inventory: endpoints found; eligible when the handler reads or writes personal data | Every item is guarded, or established as ineligible. An item has a guard when an authentication or authorisation guard is in its resolved middleware chain, which satisfies it even if its eligibility is unknown | Never automatically: a public endpoint such as sign-up is legitimate | Needs review for each unguarded endpoint confirmed to handle personal data. Unknown for an unguarded endpoint whose handling is unresolved. The report adds the guard result over the confirmed personal-data endpoints, with counts of guarded, unguarded and unresolved endpoints in the full inventory |
| 12 | No personal data in logs | T | Absence: personal-data fields reaching log or telemetry sinks | Only at complete coverage; never for dataflow in the PoC | A discovered path carries a personal-data field to a log or telemetry sink | Needs review |
| 13 | The transfer status of every recipient is established | T | Inventory: recipients found; every item is eligible | Every item's location (§4.1: destination, processing location, jurisdiction) is resolved. Where it is outside the EEA, the adequacy table is evaluated against the recipient's facts: covered, with its conditions met, or not covered. Shown with the counts, for example "4 recipients; 2 outside the EEA; 1 covered by adequacy" | Never: a transfer is not a technical failure | Unknown, with a question, for an item whose location or adequacy-relevant facts are unresolved |
| 13 | Every transfer not covered by adequacy has a recorded basis | D | Inventory: recipients found; eligible when outside the EEA and not covered by adequacy, from the T row's facts | Every eligible item has a recorded Art. 46 or 47 safeguard, or an Art. 49(1) derogation | Never: a missing mechanism is a documentation gap (§2) | Unknown, with a question. An item of unknown eligibility is unknown unless a basis is recorded anyway |
| 6 | Every recipient found is stated in the notice | T | Inventory: recipients found in code and declarations | Every item is named in the notice, by a claim at supported or better | Never automatically: a failed search for the recipient's name, aliases and catalogue categories shows only that those words are absent, since the notice may describe the recipient in other words. Violated needs an exhaustive criterion that establishes the omission; the PoC defines none, so only a recorded judgement settles it as violated | Needs review when only a matching category is named (Art. 13(1)(e) allows categories, and whether the category suffices is judgement), or when no matching wording is found. Unknown while a naming claim is only proposed |
| 6 | Every intended transfer found is stated in the notice | T | Inventory: recipients found; eligible when outside the EEA | Every eligible item's transfer is stated, by a claim at supported or better | Never automatically, as in the row above | Needs review or unknown, as in the row above |
| 6 | A privacy notice is supplied | D | Declaration: a notice document recorded in the approved context | It is recorded | Never (§2) | Unknown, with a question |
| 3 | A retention or deletion mechanism per datastore holding personal data | T | Inventory: datastores found; eligible when they hold personal data | Every eligible item has a mechanism: a TTL or lifecycle setting, or a scheduled deletion operation on it | Never automatically: a mechanism may live outside the analysed repositories | Needs review, with a question |
| 3 | A declared retention period per datastore or category | D | Inventory: the same datastores, with the same eligibility | Every eligible item has a declared period | Never (§2) | Unknown, with a question |

- **Requirement 12, logs** (decision 0018, 2026-12-17). A discovered path counts when a non-AI check supports it. Personal data that arrives unchanged or only reformatted is violated. Data that arrives hashed, encrypted or truncated needs review. So does a flow supported only by an Opengrep trace, which does not show that the value arrived unchanged: Opengrep's rules do not know `createHash`, for example.
- **"Never automatically" means no automated run reports violated for that check.** Violated needs the item's failure to be established, and these checks cannot establish it from code, configuration or a text search. The technical checks marked so are:
  - requirement 3, retention mechanism;
  - requirement 6, both rows;
  - requirement 9, erasure at processors;
  - requirement 12, encryption at rest and access control.

  Their worst automated values are needs review or unknown. Requirement 13's technical row has no violated value at all. Ground truth for "Evaluation design corrections for the revised scope" (#83) labels accordingly: where the constructed truth is a failure, the admissible automated output is needs review or unknown, as in the table, and never violated (`verification.md` §3.8). The owner confirmed this on 2026-12-10.
- **Requirement 12 access control** keeps its full-inventory verdict, which is often unknown because a bounded flow search cannot establish that an endpoint handles no personal data. The added counts show the reviewer which endpoints need evidence.
- **Requirement 6 depends on confirmation.** A claim that the notice names a recipient, its category or a transfer comes from an AI extraction with a quote. It stays proposed (`docs/knowledge/business-context.md` §6) until a person confirms it, or until a relevance check that the claim type defines passes. Until then the item is unknown, with a question that shows the quote.
- **Legal facets.** Requirements 3, 9, 12 and 13 have one, and it stays needs review until a person records a judgement. Requirement 6 has none: its facets are T and D only.
- **The coverage of an inventory** names the inventory's query, the items found and what was not examined (`verification.md` §3.6). For requirement 6 it also names the supplied documents searched.
- **Every recipient-category match** uses categories recorded in the provider catalogue (§4.1), so each catalogue entry also carries the recipient categories it belongs to.

## 5. Coverage: the pack adds to the core and never restricts it

- The claim types each requirement needs become mandatory coverage for the investigations.
- The understanding objectives (architecture, business processes, data inventory) run regardless of any pack.
- A pack only adds coverage.

## 6. Implementation guidance and acceptance criteria

No separate engine is involved.

- **Acceptance criteria are deterministic.** Each check has an acceptance-criterion template, instantiated on the application's entities. Example: "erasure reaches `orders-db.customer`, `crm-sync` and `mail-provider`; met when each has a deletion that targets the subject's records and is reachable from the erasure trigger" (§4.2). A deletion of other records, such as a clean-up job, does not meet it.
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
