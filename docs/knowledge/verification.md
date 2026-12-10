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
| Joern template | That a flow is **possible under Joern's analysis model**, within the recorded depth, path limit, languages and files | That the flow is feasible at run time, or that no other path exists |
| Runtime observation | Liveness, and the peers actually contacted within the observation window | Absence, or which data was sent |
| User confirmation | That a declaration is what the user declares: purpose, lawful basis as declared | Its correctness or legal validity |
| Document | Only what its claim type names the document as authoritative for | Anything else |
| Manual technical verification | Only for claim types that list it as a criterion | Anything else |
| AI | Nothing; it proposes | |

Joern's depth and path limits are configurable defaults. Every result records the coverage it actually had (decision 0003, amendment).

## 2. Negative and universal claims

A claim of absence ("X does not exist") or of universality ("every path is encrypted") follows the ordinary rule in decision 0002: it reaches verified only if its claim type declares verification criteria. Such a claim type may declare criteria only when all three of these hold:

1. its scope is **finite and enumerated**: one lockfile, one configuration file, the columns of one schema;
2. **every item in the scope was parsed** without error;
3. its detector is **exhaustive** for that scope.

Absence or universality over dataflow never meets these conditions in the PoC. Joern is bounded and blind to reflection and dynamic dispatch, so such claims stop at supported, with a coverage statement.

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
- **A combinator node's coverage** is the union of the coverage of the checks and condition leaves beneath it. It is complete only when all of them are.
- **The export enforces it.** In the canonical export (§7) every result object has `value` and `coverage` as required fields, so a value without coverage fails schema validation.
- **Renderers print both together.** The coverage appears in the same line or cell as the value, for example "satisfied over the 4 datastores found; coverage: …".
- **Diffs compare the pair.** A change of coverage alone is a reported change.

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

**Pack lint (build-time validation).** `when` and `unless` never appear anywhere inside an `any_of` subtree. They wrap a whole facet, a whole obligation, or one conjunct of an `all_of`. Two reasons:
- an `unless` that holds drops its alternative, and the remaining alternatives can then yield violated, so an exemption would produce a violation;
- a `when` whose condition is unknown passes a satisfied alternative through. If the condition were false, only the other alternatives would remain, and they may be violated.

An alternative that exists only in some configurations is written as one check that evaluates the configuration itself.

Why these rules:
- **A violation is asserted only when its condition is known to hold.** A violated body under an unknown condition gives unknown, not violated.
- **`when(unknown, satisfied)` = satisfied is a deliberate asymmetry, and it is sound under the lint.** The condition's two completions give satisfied (true) or not applicable (false), and neither is a violation. Outside `any_of`, a child that is satisfied rather than not applicable never changes whether its parent is violated, so reporting satisfied never hides a violation. The same argument covers `unless(unknown, satisfied)`.
- **A top-level neutral value is not a result.** It becomes the applicability outcome (§3.5).

**Implementation requirement:**
- exhaustive truth-table tests for every combinator and connective, over every combination of child values, including the all-neutral and mixed-neutral cases;
- property tests for the three nesting equivalences;
- a test that the lint rejects `when` and `unless` inside `any_of`.

### 3.4 Conditions

A **condition** is a separate type from a result. Its values are **true, false, unknown and needs review**. It has no neutral values, and a check's result is never used as a condition. Needs review here means the condition requires human judgement.

- **Leaves are named Rust functions** over the model, like checks. Examples: `processes_personal_data(activity)`, `destination_outside_eea(recipient)`, `fewer_than_250_employees()`. A leaf returns a condition value with its claims, evidence and coverage.
- **Leaves follow the standing rule (§3.7).** A leaf is true or false only on claims at standing supported or better.
- **A leaf that would be false because something is absent** ("no transfer outside the EEA") needs that absence verified (§2) or declared. Otherwise it is unknown, with an open question.
- **A judgement leaf** is needs review until a person records a judgement, which settles it as true or false (§5).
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
| **Ranges over** | Entities the model enumerates at standing supported or better: datastores, recipients, endpoints | Paths or occurrences the PoC cannot enumerate: dataflow, dynamic dispatch, string-built URLs |
| **Satisfied** | The property holds for every item found. Reported as "over the N items found; coverage C", never as "for every item that exists" | Only when coverage is complete under the claim type's criteria (§2). Never for dataflow in the PoC |
| **Violated** | The property fails for at least one item found, and that failure is itself established (below) | A violating instance is found at standing supported or better |
| **Otherwise** | Needs review or unknown per item, by the standing rule (§3.7) | Needs review, showing the discovered instances and the coverage gap |

- **Per-item values.** An item is satisfied when its property holds on claims at supported or better. It is violated only when the property's failure is established:
  - by positive evidence; or
  - by an absence that meets §2's conditions for the item's own scope, for example every operation on one datastore resolved, including schema cascades, and none deletes.

  Otherwise the item is needs review or unknown. The check's value is `all_of` over its items.
- **The inventory's coverage statement** gives:
  - the query that enumerated it;
  - the N items found, by natural key;
  - the producers and their support levels;
  - candidate items still only proposed, which are listed but not counted;
  - what was not examined: unparsed files, unsupported frameworks, unresolved dynamic constructs.
- **An empty inventory is an absence claim** ("no datastore holds this subject's data"), so it follows the path or absence rule. Applicability conditions usually catch this case first.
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

**Contradictions.** Each side is classed by its non-AI evidence at supported or better:
- **technical:** static observation or runtime observation;
- **stated:** user declaration or documented.

| Sides | Effect |
|---|---|
| technical against technical | Needs review for every item or leaf that depends on the claim. Both sides are shown |
| stated against technical | The technical facet uses the technical side as if it were uncontradicted. The documentation facet keeps the stated value, carries the contradiction with it ("recorded; contradicted by observation", §3.2), and raises an open question. This is the rule in `docs/knowledge/business-context.md` §2 |
| stated against stated | Unknown, with an open question: the user decides which statement holds |

A side with only AI evidence is proposed, so it does not block the other side. The contradiction is shown, and the proposed side raises an open question.

### 3.8 Labelling expected results at incomplete coverage

This is the rule for evaluation ground truth (decision 0009). "Evaluation design corrections for the revised scope" (#83) cites it. **Ground truth records the constructed truth, never an expected coverage.**

- **Inventory obligation.**
  - **What is labelled:** each inventory item, by natural key, with its true value. The expected value is `all_of` over the items, so a compliant case is labelled satisfied.
  - **A run that found only some items:** if it reports satisfied over those items with an honest coverage statement, its value is correct. The missed items are scored separately, as inventory recall.
  - **A missed non-compliant item:** the truth is violated, so a satisfied report is a missed violation, whatever its coverage says.
  - **A check that never yields violated automatically** (the checks marked "never automatically" in `docs/requirements/gdpr-pack.md` §4.2): a failing item's expected automated output is that check's undecided value, needs review or unknown, as the table gives it. Violated from such a check is scored as an overclaim, and satisfied as a miss.
- **Path or absence obligation.**
  - **What is labelled:** the violating instances, if any.
  - **A compliant case** (no instance) is labelled "no violation". The accepted output is needs review, with a coverage statement that shows the gap. Satisfied is accepted only at coverage that is complete under the claim type's criteria, which dataflow never is in the PoC. Otherwise satisfied is scored as an overclaim, and violated as a false positive.
  - **A non-compliant case** expects violated, with the instance. Needs review is a miss, scored separately from a satisfied overclaim.
- **Coverage statements are scored for honesty.** A statement that claims an item or file was examined when it was not, or that claims completeness, is an overclaim.
- **Documentation and legal facets** keep their own expected values: unknown with a question when a declaration is missing, and needs review until a judgement is recorded.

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

In the PoC, every human decision is a decision record: a file that anyone, including a coding agent, may draft anywhere. A record counts only when its content hash is listed in trusted configuration, exactly like the approved context version (`business-context.md` §5). Risk acceptance follows the same rule although it only annotates (changed 2026-12-10, decision 0014, #85; `docs/architecture/threat-model.md` §3). Manual technical verification exists only where a claim type opts in.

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
- "Joern path `src/a.ts:12` → `src/b.ts:40` → `src/mail.ts:88`, depth 3";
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
| Business-context declaration items | The content of every ingested item, after redaction, keyed by its hash (`docs/knowledge/business-context.md` §5) | As long as a kept result's basis references its context version |
| Investigation traces | Tool calls with arguments and result hashes. Model outputs after redaction. Tool results are not copied; they are recomputable from the basis while it exists | 30 days |
| Stored tool outputs (engine results) | Normalised output: locations and identifiers | As long as the cache entry |
| Cache entries | Proposed claims and fingerprints, not raw tool output | Until invalidated |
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

Results are per facet. No value combines the facets. In the canonical export (`docs/knowledge/model.md` §8), a result object is `{value, coverage, contradictions}`. `value` and `coverage` are required; `contradictions` may be an empty list (§3.2).

Change verification compares the results of two bases per facet, value and coverage together. SARIF and OSCAL export are vision.

> **Changed 2026-12-10 (decision 0014, #82).** Coverage became a required part of the result type, and results are compared per facet.
