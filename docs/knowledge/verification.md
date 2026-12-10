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
- A requirement check that needs a universal property returns **needs review** when coverage is incomplete. It shows the discovered paths and the coverage gap.

## 3. Requirement evaluation

### 3.1 Two separate evaluations

- **Applicability:** does the requirement apply? The outcome is applies, not applicable, exempt, unknown or needs review.
- **Result:** for a requirement that applies, or whose applicability is unknown: satisfied, violated, needs review or unknown.

When applicability is unknown, the result is still computed and reported as "applicability unknown; if it applies: X". A result is never shown as satisfied because the requirement was not applicable.

### 3.2 Values

| Value | Meaning |
|---|---|
| **Final values** | satisfied, violated, needs review, unknown |
| **Neutral values** (inside expressions only) | **not applicable**: a `when` condition is false; **exempt**: an `unless` exception holds, with its evidence |

A condition evaluates to true, false, unknown or needs review. "Needs review" here means it requires human judgement.

### 3.3 Combinators

A requirement's applicability and its implementation are each an expression tree in the pack, built from five combinators over named checks. A check is Rust code that reads the model and returns a final value with its claims and evidence. No general rule language is used.

| Combinator | Rule |
|---|---|
| `check(name)` | The check's value |
| `all_of(children)` | Drop neutral children. If none remain: exempt if any child was exempt, otherwise not applicable. Otherwise the first present in the order **violated, unknown, needs review, satisfied** |
| `any_of(children)` (alternative implementations) | Drop neutral children. If none remain: as for `all_of`. Otherwise the first present in the order **satisfied, needs review, unknown, violated** |
| `when(condition, body)` | false → not applicable. true → the body. unknown → the body if it is satisfied or neutral, otherwise unknown. needs review → the body if it is satisfied or neutral, otherwise needs review |
| `unless(exception, body)` | true → exempt. false → the body. unknown → the body if it is satisfied or neutral, otherwise unknown. needs review → the body if it is satisfied or neutral, otherwise needs review |

Why these rules:
- **A violation is asserted only when its condition is known to hold.** A violated body under an unknown condition gives unknown, not violated.
- **"Exempt" outranks "not applicable" when everything drops out,** because an exemption is a claim that must stay visible with its evidence.
- **A top-level neutral value is not a result.** It becomes the applicability outcome (not applicable or exempt).

**Implementation requirement:** exhaustive truth-table tests for every combinator over every combination of child values, including all-neutral and mixed-neutral cases.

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
| Professional or legal judgement | Settles a check or condition that needs review, as satisfied or violated. Shown as "by the user's judgement", never as AppIntel's | Touches technical claims |
| Risk acceptance | Nothing in the result. It annotates a violated, unknown or needs-review result with an owner, scope, expiry and rationale | Turns a result into satisfied |
| Manual technical verification | Verifies a claim, but only of a claim type that lists it, recording the method, reviewer, scope and evidence examined | Applies to any other claim type |

In the PoC, every human decision is a decision record: a file that anyone, including a coding agent, may draft anywhere. A record counts only when its content hash is listed in trusted configuration, exactly like the approved context version (`business-context.md` §5). Risk acceptance follows the same rule although it only annotates (changed 2026-12-10, decision 0014, #85; `docs/architecture/threat-model.md` §3). Manual technical verification exists only where a claim type opts in.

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
| Investigation traces | Tool calls with arguments and result hashes. Model outputs after redaction. Tool results are not copied; they are recomputable from the basis while it exists | 30 days |
| Stored tool outputs (engine results) | Normalised output: locations and identifiers | As long as the cache entry |
| Cache entries | Proposed claims and fingerprints, not raw tool output | Until invalidated |
| Logs | Ids, timings, errors; never content | 7 days |
| Reports and exports | Snippets rendered through redaction; never personal values | Owned by the user |

The detailed threat model, including what is sent to the Claude API, is `docs/architecture/threat-model.md` (decision 0008).

## 7. Results per basis

Each result records:
- the basis;
- the requirement pack version;
- the expression evaluated and each check's value;
- the claims and evidence behind it;
- any human decisions.

Change verification compares the results of two bases. SARIF and OSCAL export are vision.
