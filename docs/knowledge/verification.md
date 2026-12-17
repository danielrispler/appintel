---
status: accepted
date: 2026-12-09
ticket: "Verification and evidence: methods and per-requirement results" (#48)
decision: 0006
---

# Verification, evidence and requirement results

This builds on decision 0002 (origin, standing, verification criteria) and decision 0005 (the knowledge model). It was settled with the user in three rounds of #48.

## 1. What each method can establish

| Method | Can verify | Cannot establish |
|---|---|---|
| Deterministic extraction | That a declared structure exists: a route, a column, an imported SDK, a call site | That it is executed |
| Opengrep anchored query (decision 0015; was Joern template) | That a flow is **possible under the engine's taint model**, within the recorded depth, path limit, languages and files | That the flow is feasible at run time, or that no other path exists |
| Path check over Oxc (decision 0018; only if it passes its gate) | That each cited step of a flow joins the next in the code, with the value unchanged or transformed by named operations | That the path runs, that no other path exists, or anything about a step it cannot join |
| Runtime observation | Liveness, and the peers actually contacted within the observation window | Absence, or which data was sent |
| User confirmation | That a declaration is what the user declares: purpose, lawful basis as declared | Its correctness or legal validity |
| Document | Only what its claim type names the document as authoritative for | Anything else |
| Manual technical verification | Only for claim types that list it as a criterion | Anything else |
| AI | Nothing; it proposes | |

The engine's depth and limits (Opengrep `interfile_depth`; Joern's depth and path limit before decision 0015) are configurable defaults. Every result records the coverage it actually had (decision 0003, amendment).

## 2. Negative and universal claims

A claim of absence ("X does not exist") or of universality ("every path is encrypted") follows the ordinary rule in decision 0002: it reaches verified only if its claim type declares verification criteria. Such a claim type may declare criteria only when all three of these hold:

1. its scope is **finite and enumerated**: one lockfile, one configuration file, the columns of one schema;
2. **every item in the scope was parsed** without error;
3. its detector is **exhaustive** for that scope.

Absence or universality over dataflow never meets these conditions in the PoC. The confirmation engine is bounded and blind to reflection and dynamic dispatch, so such claims stop at supported, with a coverage statement.

Each negative claim type is **worded as narrowly as its check**.
- "Lockfile X declares no package from the analytics catalogue" is verifiable.
- "The service uses no analytics SDK" is not, because a script tag, a CDN load or vendored code escapes the lockfile.

**Discovered paths are not all possible paths.**
- A flow property evaluated on the weakest path (decision 0005) is a statement about the **discovered** paths: "all 3 discovered paths are encrypted; coverage: depth 4, TypeScript and Go, 2 files unparsed".
- It is never stated as "the flow is encrypted" unless the coverage is complete under the claim type's criteria.
- A check over a **path or absence obligation** returns **needs review** when it finds no violation and coverage is incomplete. It shows the discovered paths and the coverage gap.
- A check over a **bounded, enumerated inventory** instead returns a coverage-qualified satisfied or violated (§3.6).

> **Changed 2026-12-10 (decision 0014, #82).** The last bullet said every check needing a universal property returns needs review at incomplete coverage. That now holds for path and absence obligations only; inventory obligations follow §3.6. This resolves the conflict with `docs/requirements/gdpr-pack.md` §2.

## 3. Requirement evaluation

> **Changed 2026-12-10 (decision 0014, #82).** A result is now a value together with its coverage (§3.2). `when` and `unless` were redefined so that nesting order never decides a value, a lint keeps them out of `any_of`, and `any_of` follows the one doubt order, unknown before needs review (§3.3). Five sections were added:
> - conditions as their own type (§3.4);
> - the applicability outcome table (§3.5);
> - coverage-qualified results (§3.6);
> - the rule from claim standing to check values (§3.7);
> - the labelling rule for ground truth (§3.8).
>
> Decision 0006 carries the amendment.

### 3.1 Two separate evaluations

- **Applicability:** does the requirement apply? The outcome is applies, not applicable, exempt, unknown or needs review (§3.5).
- **Result:** for a requirement that applies, or whose applicability is unknown: satisfied, violated, needs review or unknown.

When applicability is unknown, the result is still computed and reported as "applicability unknown; if it applies: X". A result is never shown as satisfied because the requirement was not applicable.

### 3.2 Values and the result type

| Value | Meaning |
|---|---|
| **Final values** | satisfied, violated, needs review, unknown |
| **Neutral values** (inside expressions only) | **not applicable**: a `when` condition is false; **exempt**: an `unless` exception holds, with its evidence |

**A result is a value together with its coverage statement.** Every check, every combinator node and every facet yields the pair (value, coverage). The value is never available alone:
- **A check's coverage** is the coverage of what it ranged over (§3.6).
- **A combinator node keeps coverage per child, never merged.** Each child's coverage stays attached to that child's predicate. The node also names its **deciding children**, the children whose values produced its value:
  - `all_of`: the children at the node's value, or every non-neutral child when the value is satisfied;
  - `any_of`: the children at the node's value, or every non-neutral child when the value is violated;
  - `when` and `unless`: the guard and the body;
  - all children neutral: the exempt children, or all of them.

  A node's coverage is complete only when every child's coverage is.
- **The node also names `limited_by`:** every child that is not deciding but has incomplete coverage, including a neutral child over a partly enumerated inventory. Items it missed could still change the aggregate.
- **The export enforces it.** In the canonical export (§7) every result object has `value`, `coverage`, `decided_by` and `limited_by` as required fields (`limited_by` may be empty), so a value without coverage fails schema validation.
- **Renderers print the coverage of the deciding children and of the `limited_by` children with the value,** in the same line or cell. Example: "satisfied by the alternative 'deletion call' over the 2 processors found; coverage: …; limited by: 'erasure process recorded', 3 files unparsed".
- **Diffs compare value, deciding children, each child's coverage and the identities of the contradictions** (by claim key). A new contradiction is a reported change even when value and coverage are unchanged.

A result also carries any contradiction it rests on (§3.7), under the same rules.

No new value is added. Decision 0006 rejected "partial": the coverage statement says what is partial.

### 3.3 Combinators

A requirement's applicability and each of its facets is an expression tree in the pack. The trees are built from five combinators over named checks and conditions (§3.4). A check is Rust code that reads the model and returns a result (§3.2) with its claims and evidence. No general rule language is used.

U and NR (unknown, needs review) are the **undecided** values. Their **doubt join** is U if any of the joined values is U, otherwise NR.

**One doubt order everywhere: unknown before needs review.** It holds in `all_of`, `any_of`, `when`, `unless` and the condition connectives (§3.4). Unknown can be resolved by more information, and that information should be sought before a person is asked, because it may make the judgement moot.

| Combinator | Rule |
|---|---|
| `check(name)` | The check's result |
| `all_of(children)` | Drop neutral children. If none remain: exempt if any child was exempt, otherwise not applicable. Otherwise the first present in the order **violated, unknown, needs review, satisfied** |
| `any_of(children)` (alternative implementations) | Drop neutral children. If none remain: as for `all_of`. Otherwise the first present in the order **satisfied, unknown, needs review, violated** |

> **Changed 2026-12-10 (decision 0014, #82; owner's decision).** `any_of` ranked needs review before unknown, the reverse of every other rule. It now follows the one doubt order. This changes only which undecided label is shown; it never turns a decided value into an undecided one, or the reverse.
| `when(c, body)` | Table below |
| `unless(e, body)` | Table below |

`when(c, body)`, with c a condition (rows) and the body's value (columns):

| c | satisfied | violated | unknown | needs review | not applicable | exempt |
|---|---|---|---|---|---|---|
| true | satisfied | violated | unknown | needs review | not applicable | exempt |
| false | not applicable | not applicable | not applicable | not applicable | not applicable | exempt |
| unknown | satisfied | unknown | unknown | unknown | not applicable | exempt |
| needs review | satisfied | needs review | unknown | needs review | not applicable | exempt |

`unless(e, body)`, with e an exception condition:

| e | satisfied | violated | unknown | needs review | not applicable | exempt |
|---|---|---|---|---|---|---|
| true | exempt | exempt | exempt | exempt | exempt | exempt |
| false | satisfied | violated | unknown | needs review | not applicable | exempt |
| unknown | satisfied | unknown | unknown | unknown | not applicable | exempt |
| needs review | satisfied | needs review | unknown | needs review | not applicable | exempt |

**Nesting order never decides a value.** Three equivalences hold for every value of c, e and the body:
- `when(c1, when(c2, b))` = `when(c1 ∧ c2, b)`
- `unless(e1, unless(e2, b))` = `unless(e1 ∨ e2, b)`
- `when(c, unless(e, b))` = `unless(e, when(c, b))`

∧ and ∨ are the condition connectives in §3.4. Any direct nesting of `when` and `unless` therefore reduces to the normal form `when(C, unless(E, b))`, where C is the conjunction of the conditions and E is the disjunction of the exceptions. This includes the choice between not applicable and exempt.

**Exempt outranks not applicable wherever both arise:** among the children of `all_of` or `any_of`, and under nesting, where a false `when` over an exempt body stays exempt. An exemption is a claim the user relies on and must stay visible with its evidence. One rule for both cases is what keeps nesting order irrelevant.

**Pack lint (build-time validation).** `when` and `unless` never appear anywhere inside an `any_of` subtree. They wrap a whole facet, a whole obligation, or one conjunct of an `all_of`.

**The uniform rule: within an `any_of` subtree, no node may yield a neutral value.** This rules out three things:
- `when` and `unless`;
- any named check that can return not applicable or exempt, through per-item eligibility (§3.6), through the configuration it evaluates, or otherwise.

Every pack check declares whether it can return a neutral value, and the lint enforces the rule from that declaration, without expanding the check. This subsumes the earlier ban on checks with per-item eligibility (changed 2026-12-10, #82, final round).

Two reasons for the lint:
- an `unless` that holds drops its alternative, and the remaining alternatives can then yield violated, so an exemption would produce a violation;
- a `when` whose condition is unknown passes a satisfied alternative through. If the condition were false, only the other alternatives would remain, and they may be violated.

An alternative that exists only in some configurations is written as one check that evaluates the configuration itself. Such a check returns an undecided value when it cannot tell whether the configuration holds and another alternative it contains could fail.

Why these rules:
- **A violation is asserted only when its condition is known to hold.** A violated body under an unknown condition gives unknown, not violated.
- **`when(unknown, satisfied)` = satisfied is a deliberate asymmetry, and it is sound under the lint.** The condition's two completions give satisfied (true) or not applicable (false), and neither is a violation. Outside `any_of`, a child that is satisfied rather than not applicable never changes whether its parent is violated, so reporting satisfied never hides a violation. The same argument covers `unless(unknown, satisfied)`.
- **Only the applicability tree sets applicability (§3.5).** A neutral value at the top of a facet tree is reported as that facet being not applicable or exempt, with its coverage. It changes neither the requirement's applicability nor the evaluation of the sibling facets.

**Implementation requirement:**
- exhaustive truth-table tests for every combinator and connective, over every combination of child values, including the all-neutral and mixed-neutral cases;
- property tests for the three nesting equivalences;
- a test that the lint rejects `when` and `unless` inside `any_of`.

### 3.4 Conditions

A **condition** is a separate type from a result. Its values are **true, false, unknown and needs review**. It has no neutral values, and a check's result is never used as a condition. Needs review here means the condition requires human judgement.

- **Leaves are named Rust functions** over the model, like checks. A leaf returns a condition value with its claims, evidence and coverage. It follows the standing and contradiction rules (§3.7). There are three kinds.
- **Factual leaves** ask about the application, for example `destination_outside_eea(recipient)` or `transfers_outside_eea()`.
  - **True or false only on claims at supported or better whose evidence is authoritative for that predicate** under its claim type (§4), in either polarity.
  - False through absence only on a verified negative claim (§2). False on a positive fact only when that fact is incompatible with the predicate, such as the recipient's location resolved inside the EEA by authoritative evidence.
  - **A declaration settles only declaration predicates.** Confirming a declaration establishes what was declared, not the fact (§1). So an approved "no transfers" statement cannot suppress the transfer requirement.
  - **A recipient's processing location is a factual leaf.** Only the provider catalogue, or other non-declaration evidence its claim type names, is authoritative for it. A declared location alone leaves the leaf unknown, shown with the declared value (`docs/requirements/gdpr-pack.md` §4.1).
  - Otherwise unknown, with an open question.
- **Declaration leaves** ask what the approved business-context version (`business-context.md` §5) declares, for example `fewer_than_250_employees()` or `exception_recorded("17(3)")`.
  - A leaf that asks for a declared value is unknown, with a question, when nothing is declared.
  - A leaf that asks whether something is recorded is false when the approved version has no such item.
- **Judgement leaves** are needs review until a person records a judgement, which settles them as true or false (§5).
- **Connectives are Kleene's strong three-valued `and`, `or` and `not`, with two undecided values.** When undecided values meet, the doubt join applies: unknown ranks before needs review in both `and` and `or`. With this ordering, `and` and `or` are associative and commutative, and De Morgan's laws hold.

`and`:

| | true | false | unknown | needs review |
|---|---|---|---|---|
| **true** | true | false | unknown | needs review |
| **false** | false | false | false | false |
| **unknown** | unknown | false | unknown | unknown |
| **needs review** | needs review | false | unknown | needs review |

`or`:

| | true | false | unknown | needs review |
|---|---|---|---|---|
| **true** | true | true | true | true |
| **false** | true | false | unknown | needs review |
| **unknown** | true | unknown | unknown | unknown |
| **needs review** | true | needs review | unknown | needs review |

`not`: true ↔ false; unknown and needs review are unchanged.

### 3.5 The applicability outcome

A requirement's applicability tree has the normal form `when(A, unless(X, ·))` (§3.3). A is the conjunction of its conditions and X the disjunction of its exceptions. The outcome is:

| A (rows), X (columns) | true | false | unknown | needs review |
|---|---|---|---|---|
| **true** | exempt | applies | unknown | needs review |
| **false** | exempt | not applicable | not applicable | not applicable |
| **unknown** | exempt | unknown | unknown | unknown |
| **needs review** | exempt | needs review | unknown | needs review |

- **Exempt is reported only when an exception is true,** and it outranks not applicable, as in §3.3.
- **When A is false and X is undecided,** both completions are outcomes in which the requirement does not apply. The outcome is not applicable.
- **When the outcome is unknown or needs review,** the result is still computed (§3.1).

### 3.6 Coverage-qualified results: inventory obligations and path or absence obligations

Every check has one of two obligation shapes. The pack fixes the shape per check. The five PoC requirements are classified in `docs/requirements/gdpr-pack.md` §4.2.

| | Inventory obligation | Path or absence obligation |
|---|---|---|
| **Form** | Every item of a bounded, enumerated inventory has a property. Example: every datastore holding the subject's data is reached by erasure | No instance of something exists, or every path has a property. Examples: no personal data reaches a log; every external path is encrypted |
| **Ranges over** | A base inventory of entities the model enumerates at standing supported or better (datastores, recipients, endpoints), with eligibility evaluated per item (below) | Paths or occurrences the PoC cannot enumerate: dataflow, dynamic dispatch, string-built URLs |
| **Satisfied** | The property holds for every item found. Reported as "over the N items found; coverage C", never as "for every item that exists" | Only when coverage is complete under the claim type's criteria (§2). Never for dataflow in the PoC |
| **Violated** | The property fails for at least one item found, and that failure is itself established (below) | A violating instance is found at standing supported or better |
| **Otherwise** | Needs review or unknown per item, by the standing rule (§3.7) | Needs review, showing the discovered instances and the coverage gap |

- **Per-item values.** An item is satisfied when its property holds on claims at supported or better. It is violated only when the property's failure is established:
  - by positive evidence; or
  - by an absence that meets §2's conditions for the item's own scope, for example every operation on one datastore resolved, including schema cascades, and none deletes.

  Otherwise the item is needs review or unknown. The check's value is `all_of` over its items. A property must hold for the item and the subject it is about: evidence about other records, such as a job that deletes test data, does not satisfy it.
- **Eligibility is evaluated per item, before aggregation.** A check ranges over its unfiltered base inventory, for example every recipient found. It evaluates each item as `when(eligible(i), P(i))` (§3.3), where eligibility is a factual leaf such as "outside the EEA" or "holds the subject's data". An item whose eligibility is unknown is unknown, unless its property holds anyway. It is never filtered out silently.
- **The inventory's coverage statement** gives:
  - the query that enumerated it;
  - the N items found, by natural key;
  - the producers and their support levels;
  - candidate items still only proposed, which are listed but not counted;
  - what was not examined: unparsed files, unsupported frameworks, unresolved dynamic constructs.
- **Empty and all-ineligible inventories.** This is the one definition, which §3.8 also uses.
  - **An empty base inventory** ("no recipient was found") is a broad absence claim. It follows the path or absence rule: needs review, unless the absence is verified (§2).
  - **Items found but every one established as ineligible:** the check is not applicable over the N items found, with its coverage (all children neutral, §3.3).
- **Inventories are recomputed on change.** Change verification re-executes the inventory query, so items that are new on the new basis join the inventory and are evaluated (`docs/knowledge/model.md` §7).
- **Satisfied over an inventory is not a weaker satisfied.** It means exactly what its coverage says, and the coverage cannot be separated from it (§3.2).

### 3.7 From claim standing to check values

Checks and condition leaves read claims by this rule:

| Claim standing | How it is used |
|---|---|
| verified | Used |
| supported | Used, unless the claim type or the check requires verified. A check that relies on a negative or universal claim requires verified (§2). At supported, such a claim is an observation at its coverage, and the check follows the path or absence rule (§3.6) |
| proposed (no non-AI check has passed) | Counts neither as present nor as absent. The dependent item or leaf is unknown, and an open question is raised, which may start a bounded investigation (decision 0004) |
| withdrawn | Ignored, as if never made |
| contradicted | Depends on the origins of the two sides (below) |

**Contradictions** are resolved in two steps.
1. **Derive each side's own support, ignoring the contradiction.** This is its standing as if uncontradicted (proposed, supported or verified), from evidence that passed a non-AI check.
   - A conflict enters the table below only when **both** sides are independently supported or better. Only then do both claims become contradicted.
   - Otherwise the side that is only proposed is a **challenge**: it stays proposed, the other claim keeps its standing, and an open question is raised.
2. **Classify each side by the origins of that support.**
   - **Technical** if any of it is a static or runtime observation, even when the side also has stated evidence.
   - **Stated** otherwise: user declaration or documented.

| Sides | Effect |
|---|---|
| technical against technical | Needs review for every item or leaf that depends on the claim. Both sides are shown |
| stated against technical | The technical facet and factual leaves use the technical side as if it were uncontradicted. The documentation facet and declaration leaves keep the stated side. Both carry the contradiction ("recorded; contradicted by observation", §3.2), and an open question is raised. This is the rule in `docs/knowledge/business-context.md` §2 |
| stated against stated | Unknown for every dependent item and leaf, with an open question: the user decides which statement holds |

### 3.8 Labelling expected results at incomplete coverage

This is the rule for evaluation ground truth (decision 0009). "Evaluation design corrections for the revised scope" (#83) cites it. Each check gets three separate records, scored separately:

| Record | What it holds | Scored as |
|---|---|---|
| **Constructed truth** | What is true of the application by construction. For an inventory obligation: each base-inventory item, by natural key, with its eligibility and its true property value. For a path or absence obligation: the violating instances | The source of the other two records |
| **Admissible automated output** | The values a correct run may report. The reference evaluator computes them from the constructed truth, restricted to the items or instances the run found, together with the evidence and standing the run established for each found item, by the check's rules (§3.6 and `docs/requirements/gdpr-pack.md` §4.2) | **Value accuracy:** the run's value is correct when it is admissible |
| **Detection recall** | Which constructed items and instances the run found | **Recall,** per check and end to end |

Rules for admissible outputs:
- **Inventory obligation:** §3.6 applied to the items found, with each item's admissible value. Two examples:
  - a compliant item whose notice names only a category is admissible as needs review once the run's category claim is supported, and as unknown while that claim is only proposed (an unconfirmed quotation);
  - a failing item of a check that never yields violated automatically is admissible as needs review or unknown, as the table gives it, and never as violated.
- **Path or absence obligation:**
  - when no violating instance was found, needs review is admissible, and satisfied only when the run's coverage meets the claim type's completeness criteria (§2);
  - when an instance was found, violated is admissible.
- **Empty base inventory:** as in §3.6, needs review is admissible. Satisfied or not applicable is admissible only on a verified absence.
- **Documentation and legal facets:** unknown with a question where a declaration is missing, and needs review until a judgement is recorded.

**Value accuracy and detection are scored apart.** A satisfied result over the items found has a correct value when those items are all compliant, even if a missed item fails. The missed failing item counts as a detection miss, not as a value error.

**Completeness claims are scored against evidence.**
- A coverage statement that claims completeness is correct when the run's evidence meets the claim type's criteria (§2) and the constructed truth has no item or instance outside it. Otherwise it is an overclaim.
- A statement that claims an item or file was examined when it was not is an overclaim.

> **Changed 2026-12-10 (#82, after the formal review).** The first version mixed truth with expected output, defined the empty case twice and called every completeness claim an overclaim.

## 4. Confidence

Confidence has three ordinal levels, derived from evidence. It ranks claims and is **never a substitute for verification criteria**. Each claim type names its **authoritative evidence** and may state **caps**.

| Level | Rule |
|---|---|
| High | Verified, or supported by authoritative evidence with complete coverage for the claim type |
| Medium | Supported by non-authoritative non-AI evidence, or authoritative evidence with incomplete coverage |
| Low | Proposed only |

Two adjustments, applied in this order:
1. **Corroboration, only if the claim type opts in.** Two independent non-authoritative sources lift medium to high. Example: a static call site and a runtime span for the same peer.
2. **Caps, applied last, always win.** An unresolved contradiction caps the claim at low. A claim type's own caps apply. Nothing applied earlier can lift a claim above a cap.

The model's own probability is recorded for analysis and never used (decision 0002).

## 5. Human decisions

There are four kinds. Each is a separate record with:
- who made it, when, and why;
- its scope;
- the basis it applies to;
- the evidence examined.

Each is reopened when its dependencies change.

| Kind | Changes | Never |
|---|---|---|
| Confirmation of a business declaration | Establishes the declaration as declared | Makes it correct or lawful |
| Professional or legal judgement | Settles a check that needs review as satisfied or violated, or a condition that needs review as true or false. Shown as "by the user's judgement", never as AppIntel's | Touches technical claims |
| Risk acceptance | Nothing in the result. It annotates a violated, unknown or needs-review result with an owner, scope, expiry and rationale | Turns a result into satisfied |
| Manual technical verification | Verifies a claim, but only of a claim type that lists it, recording the method, reviewer, scope and evidence examined | Applies to any other claim type |

In the PoC, every human decision is a decision record: a file that anyone, including a coding agent, may draft anywhere. A record counts only when its content hash is listed in trusted configuration, exactly like the approved context version (`business-context.md` §5). Risk acceptance follows the same rule although it only annotates (changed 2026-12-10, decision 0014, #85; `docs/architecture/threat-model.md` §3). Manual technical verification exists only where a claim type opts in. **Revoking approval** (removing a record's hash from trusted configuration) is a dependency change. Every claim, condition and result that relied on the record is re-evaluated without it (changed 2026-12-10, #82).

> **Changed 2026-12-10 (decision 0014, #82).** The judgement row said a judgement settles "a check or condition … as satisfied or violated". That mixed the two types: a check is settled as satisfied or violated, and a condition as true or false (§3.4).

## 6. Evidence, verification records and retention

### 6.1 Locators

Evidence stores **locators and hashes, not copies** of code, documents or values.

| Origin | Locator |
|---|---|
| Code | Repository, commit or working-state id, path, line and column range, content hash of the range |
| Document | Document id and hash, passage offsets, hash of the quoted text |
| Declaration | Declaration id and business-context version |
| Runtime | Capture file hash, trace and span id, attribute keys (never values), window |
| Tool output | Id of the stored normalised output |

Reports render code and document snippets from the source at display time, through redaction. A changed source is detected by its hash.

### 6.2 Verification records: historical explainability without copies

Hashes detect change but cannot reconstruct missing sources: a deleted branch, an overwritten document, a removed trace file, an expired working state. Every check that moves a claim's standing therefore leaves a **verification record**:
- the claim, the check and its version, and the method;
- the locators and hashes examined;
- the result;
- a **normalised statement of what was established**, built from identifiers and locations only.

Examples of established statements:
- "extractor found route `POST /orders` handled by `OrderController.create`";
- "Opengrep trace `src/a.ts:12` → `src/b.ts:40` → `src/mail.ts:88`, depth 3";
- "span: service `checkout` → `payments:443`, 2026-12-01T10:00 to 10:15".

Further rules:
- **Free text is redacted.** Any free text in a record, such as a document passage that a claim type needs quoted, passes through the same redaction as prompts.
- **Records are kept as long as the claims they explain.** An old report stays explainable after its sources are gone: the reader sees what was checked and what was established, and that the source is no longer available.
- **No new infrastructure.** The record is the standing history that decision 0002 already requires, with the established statement added.

### 6.3 One minimisation rule for everything persisted

Locator-only evidence does not stop sensitive data being kept elsewhere. **Everything AppIntel persists or exports passes the same redaction and minimisation step:** secrets and personal values are removed, and identifiers and locations are kept.

| Data | What is kept | Retention (default; configurable) |
|---|---|---|
| Claims, evidence locators, verification records, results, human decisions | Identifiers, locations, hashes, established statements | As long as the analysis history is kept |
| Business-context declaration items | The content of every ingested item, after redaction, keyed by its hash, and each version's manifest (its list of item hashes) (`docs/knowledge/business-context.md` §5) | Pinned while the version's hash is approved in trusted configuration, or while a kept result's basis references the version |
| Investigation traces | Tool calls with arguments and result hashes. Model outputs after redaction. Tool results are not copied; they are recomputable from the basis while it exists | 30 days |
| Stored tool outputs (engine results) | Normalised output: locations and identifiers | As long as the cache entry |
| Cache entries | Proposed claims, the arguments of the tool calls to run again, and fingerprints; not raw tool output (arguments added 2026-12-17, decision 0018) | Until invalidated |
| Logs | Ids, timings, errors; never content | 7 days |
| Reports and exports | Snippets rendered through redaction; never personal values | Owned by the user |

The detailed threat model, including what is sent to the Claude API, is `docs/architecture/threat-model.md` (decision 0008).

> **Changed 2026-12-10 (decision 0014, #82).** Declaration items are the one input stored as content, so that an approved context version stays recoverable from its hash. They are the user's business statements, not code or personal values, and they pass the same redaction.

## 7. Results per basis

Each result records:
- the basis;
- the requirement pack version;
- the expression evaluated, and each check's and condition's value with its coverage;
- the claims and evidence behind it, and any contradiction it rests on;
- any human decisions.

Results are per facet. No value combines the facets. In the canonical export (`docs/knowledge/model.md` §8), a result object is `{value, coverage, decided_by, limited_by, contradictions}`. A combinator node's `coverage` is keyed by child. `value`, `coverage`, `decided_by` and `limited_by` are required; `limited_by` and `contradictions` may be empty lists (§3.2).

Change verification compares the results of two bases per facet. It compares value, deciding and limiting children, each child's coverage and contradiction identities. SARIF and OSCAL export are vision.

> **Changed 2026-12-10 (decision 0014, #82).** Coverage became a required part of the result type, and results are compared per facet.
