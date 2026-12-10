---
status: accepted
date: 2026-12-10
ticket: "Independent review findings: assessment and revised PoC scope" (#73)
decision: 0014
---

# Assessment of the independent audit (2026-12-09)

An external audit (Gemini through Antigravity, read-only) reviewed the whole plan. Its full report is held by the owner.

**Method.** Six independent verifiers each took one area and re-checked every claim against the actual code, the raw JSON results and the documents. They recomputed numbers from the existing results and fetched primary sources for external facts. Nothing was re-run, no repository file was changed, and no API credits were spent.

**Verdicts:**
- **C:** correct.
- **P:** partially correct.
- **I:** incorrect.
- **U:** unverified.

**Classes:**
- **Blocker:** must be fixed before the dataset freeze or before implementation.
- **Doc:** a documentation inconsistency.
- **Pref:** an architectural preference.
- **Spec:** a speculative concern.

**Overall:** about two thirds of the findings hold. Several are overstated or wrong. Each area also had defects the audit missed, of similar weight to the ones it found. The audit's verdict, "do not start M0 as planned; remediate first", is accepted. Its scope cut is accepted only in part (decision 0014).

## 1. Storage benchmark and decision 0001 (audit C1)

| Claim | Verdict | Evidence |
|---|---|---|
| Projection tracking bug | **C**, Blocker (prototype) | **Code:** `projected.rs:215-235` advances the served snapshot for any child of a served head, so the feature commit takes it over and the merge misses.<br>**Fallbacks:** every one is accounted for by the later D2/D3 reads plus 6 checks (pg+petgraph L: 160+44+33+6=243).<br>**Invalid:** the D2/D3 projection numbers are SQL numbers.<br>**Valid:** §4.1 projection speed and the 0.31 s rebuild. |
| "3.5–5×" write scaling | **C**, Doc | Recomputed from the raw JSON: PostgreSQL k=1→8 gives 2.7–3.7× at M/L, SQLite 0.70–1.15×. The direction holds; the size is wrong. |
| D3 too small and biased | **C** | **Size:** 6 commits per writer (`gen.rs:1006`) and about 16 reader samples.<br>**Bias:** the `cte` variant was forced (`main.rs:47`), 10.9× slower than `step` on SQLite against 1.5× on PostgreSQL; `temp_store=0`.<br>**Unverified:** that the 3.1 GB of extra disk is WAL. |
| sqlite+petgraph omitted; delta+projection never run | **P**, Doc | Both are true. But "beats PostgreSQL on every metric" is false: it is slower on Q7 (131 vs 19 ms at L), Q2, Q4, Q5 and Q6. |
| Cold start, reader manifest, memory, race, flags | **C** | **Cold start:** the JSON field is honest, but the results doc mislabels it (true total ≈0.43 s).<br>**Reader:** `harness.rs:1012` opens the reader with a Flat manifest, so sqlite-delta's reader queried an empty manifest.<br>**Memory:** 45 → 70 MB.<br>**Race and flags:** real, at `projected.rs:84-91` and `petgraph_proj.rs:44`. |
| postgresql_embedded costs | **Mostly C** | **Verified:**<br>- a third-party archive from theseus-rs whose signature is not verified, 261 MB, ad-hoc signed, bundling LLVM and Python;<br>- a liveness check that only tests whether the pid file exists;<br>- `Drop` stops a server another process uses;<br>- initdb is skipped when a `postgresql.conf` already exists.<br>**Corrections:** about 166 extra crates, not 211; the benchmark ran with fsync on.<br>**Unverified:** that it refuses to run as root. |
| "Imposed purely to serve D3" | **P** | "One SQL dialect for life" is a real reason that needs no number. But the deciding workload belongs to hosted mode, which is outside the PoC. |

**Missed by the audit:**
- The projection also followed D3's feature branches.
- The D2 comparison of reader degradation is confounded by the forced `cte` variant.

## 2. Joern (audit C2)

| Claim | Verdict | Evidence |
|---|---|---|
| Not tested on the evaluation stack | **P** | No Next.js, TSX, Prisma or Drizzle in the tests. But 15 of the 29 labels come from OTel evaluation services, and the TSX spike was already scheduled. |
| Intra-file and shallow bias | **C** | 27 of 29 flows stay in one file. 1 of the 21 found flows crosses files. 20 of 21 survive at depth 1. The Go "100%" rests on n=3. |
| False-confirmation rate never measured | **C**, Blocker | There are no negative pairs. `verify.sc:42` lacks the receiver filter. |
| 0003 vs 0008 execution-mode contradiction | **Mostly I** | 0003 never chose server mode. 0008 chose script mode explicitly. Two real nits remain: 0003 has no supersession note, and its "about 2 GB" is understated. |
| Opengrep overlooked | **P** | **Verified:**<br>- v2.1.0, LGPL-2.1;<br>- interfile taint since v2.0.0 (2026-11-13), behind a flag;<br>- reads tsconfig `paths`;<br>- supports TSX.<br>Not overlooked: our own research recommended it. But 0003 dropped it with no recorded reason, and its interfile taint was then four weeks old and unmeasured. |
| Silent completeness limits | **C** | Joern v4.0.705 source: `ReachingDefPass` skips functions above 4,000 definitions, and `AstGenRunner` excludes `docs`, `i18n`, `www`, `build` and similar directories. Both are recorded in research and missing from 0003 and 0010. |
| Helper and JDK licences unaudited | **C** | Recorded as not checked. |

**Missed by the audit:**
1. `verify.sc` keeps the shortest path between *any* of up to 71 regex-matched source nodes and the sink. A "confirmation" may therefore never touch the labelled variable (J4).
2. Default semantics pass values through unmodelled calls, so a hashed or sanitised value is "confirmed" as a raw flow (J2 goes through `sanitizeSecure`).
3. The OTel labels were tuned on evaluation services, and nothing quarantines them.
4. The 20-step path limit was never tested in targeted mode: C10 needs 17 steps.
5. No control measures Joern's value over a simple def-use pass.

## 3. Structural extraction (audit H3)

| Claim | Verdict | Evidence |
|---|---|---|
| v2 tuned on the scoring sample | **C** (numbers) | Disclosed in the research doc. 0003's headline omits held-out precision. |
| Bugs in `compare.py` and `identity_check.py` | **C** | They change no reported conclusion: re-keyed on full names, nothing collapses. Identity uniqueness was never actually tested. |
| Extraction gaps | **C**, Blocker (unplanned) | **Missing:** `new` expressions, tsconfig aliases, re-exports, renamed default imports, `.js`/`.jsx` files, and `./x.js` → `x.ts` mapping.<br>**Why it matters:** saas-starter imports everything through `@/`, and no document plans module resolution. |
| Catch-22 between 0003 and the accuracy gate | **P** | The gate is misquoted: held-out must be within 10 points, "partial" is allowed, and a failure means a rerun. The real gap is that type-dependent facts have no permitted route: 0003 rule 3 sends them to an engine, and SCIP needs `npm install`, which the threat model forbids. |
| Oxc, tsc and go/types never considered | **C** | Zero mentions in docs. Oxc offers bindings and module resolution, including tsconfig `paths`, but no types. go/types needs care because of toolchain downloads. |

**Missed by the audit:**
- The main sample's 46% "type" calls were missed by both tools.
- Go recall rested on a name-uniqueness heuristic.
- Calls to external targets were dropped from scoring.
- The reference labels were seeded from the tools' own output.

## 4. Verification semantics and the knowledge model (audit C3, H4, M3)

| Claim | Verdict | Evidence |
|---|---|---|
| No standing-to-result rule | **C**, Blocker | The audit's fix ("contradicted forces needs review") conflicts with `business-context.md:44`. |
| Combinator defects | **P** | **Real:** the condition type and its leaves are undefined. Nesting order changes U/NR and NA/EX labels, though only the label of an already unresolved result.<br>**Real, fixable with a lint:** `unless` placed inside `any_of` turns into a violation.<br>**Not a defect:** `when(U, S) = S` is a sound, documented asymmetry, not "silent erasure". |
| Technical facets collapse to needs review | **P**, Blocker for labelling | **By requirement:** 3 of 10 cannot reach satisfied (1, 2, 12), 4 can (3, 7, 8, 9), 2 are ill-defined (5, 13), and 1 is ambiguous (6).<br>**Legal facets:** needs review by design.<br>**Missed:** `gdpr-pack.md:43` contradicts `verification.md:43`.<br>**Consequence:** the labelling rule for compliant results at incomplete coverage is undefined. |
| "Combined result" undefined | **C** | Delete the term; scoring is per facet. |
| "Exactly one unit version" per claim | **P** | Replace it with a scope plus a dependency set. |
| Natural keys | **C** | AI-proposed data categories in the flow key break reproducibility. The datastore key needs a fallback. |
| Circular fingerprint cache | **I** | It is a look-up-then-revalidate cache. **Missed:** executions never share a fingerprint, so "proposed in 1 of 3 executions" cannot be computed, and Joern results have no defined read set. |
| Quote existence reaches supported | **C**, Blocker | Contradicts decision 0002. |
| Approved context hash | **C** | Approved content is unrecoverable from a hash alone. The evaluation never approves the profiles, which also breaks the applicability gate. |
| Req 6 recipients | **C** | Art. 13(1)(e) allows naming categories of recipients rather than named vendors. |

## 5. Evaluation, cost and scope (audit C4, C5, H2, M2, M4, M5)

| Claim | Verdict | Evidence |
|---|---|---|
| OTel ground truth leaked | **C**, Blocker | **Committed:** 19 OTel label rows, structural references, and extractor revisions made against OTel files.<br>**Exposure:** these sit in documents implementers are told to read, so the "first score is the headline" rule is already spent for OTel. Nothing acknowledges this. |
| Provider catalogue | **C**, Blocker | `gdpr-pack.md:96` scopes the catalogue to the test applications' providers. |
| Cut order makes a floor impossible | **C** | The audit miscounted: 4 scenarios remain, not 3. 4 < 5 is still impossible. **Missed:** three more unhandled outcome cases, and C judged against floors defined only for D. |
| Harness confound in D vs C | **C** (facts), Pref | 0009 considered and rejected the ablation the audit proposes. C answers the product question; only attribution is lost. |
| n=1 runs with a 5-point veto | **P** | The docs already disclaim significance, and the private application already gets three runs. The veto is finer than one item (one scenario ≈ 14 points). |
| Third independent adjudicator | **P** | **Missed:** Antigravity also serves Claude, so the Gemini model must be pinned.<br>**Mostly incorrect:** "Codex builds and labels"; private-application truth comes by construction. |
| Batch API | **C**, Doc | `0004:53`. |
| $4 per application | **C** (direction) | Recomputed with live pricing: $4–22 on Sonnet, mid case about $9. At the mid case, stages 1–4 come to about $130 against $99. **Missed:** the cut order saves only about $15. |
| Terms of service and the +$40 fallback | **P** | The research doc's API-key statement was never marked superseded. "Ordinary, individual usage" describes advertised limits, not a ban. $83 + $40 = $123 > $99 is right. |
| 80–110 tickets | **U** | Unmeasured either way. User time of 6–10 h looks low; a tally gives 12–25 h. |
| $78 vs $83 | **I** | Consistent: 78 plus the demonstration. |
| Runtime fixtures (M2) | **P** | A specification gap, moot now that runtime leaves the PoC. |
| Small subjects favour C (M4) | **C**, Spec | |
| Strategic warning never settled | **P** | Settled in map #1; only the digest's wording is stale. |

## 6. Security (audit H1, M1)

| Claim | Verdict | Evidence |
|---|---|---|
| Repository configuration can blind analysis | **P** | Relevant in the PoC through a coding agent editing configuration so that its own `verify` passes. The fix is to read configuration from the base and show exclusions in the coverage statement. |
| Injection suppresses findings | **P** | **Genuine gaps:** no non-AI relevance check exists for code claims, and the guidance rule has no test.<br>**Inherent limits:** the rest, which should be stated as such. |
| Forgeable human decisions | **C**, Blocker | Judgement and manual verification are CLI records, the hole 0011 closed for context approval. The threat model also lists only two trusted settings. |
| Joern sandbox | **Mixed** | **True:** the whole repository, including `.env`, is readable.<br>**Probably a misreading:** the open-DNS premise; the srt README sentence is in its Windows section.<br>**True:** the spike design does not test a deny-by-default read allowlist.<br>**Unverified:** EPERM when sandboxes nest.<br>**Low impact:** the dropped seccomp guard; `--disable-userns` is the proportionate fix. |
| Local PostgreSQL trust authentication | **I** | postgresql_embedded uses password authentication. |
| PostgreSQL data directory "in the project folder" | **C**, the most serious | The canvas says so. With initdb skipped when a `postgresql.conf` exists, a planted file gives code execution outside any sandbox. |
| Gaps in the security tests | **Mostly C** | Missing: locators, guidance schema, Mermaid, and hash enforcement. Test 10 cannot be met on macOS. |
| gitleaks and fideslang | **P** | gitleaks is MIT and has no research note; regex risk is low. The fideslang conflict is in our research but was not carried into `model.md`. |

## 7. Confirmed mistakes in our planning

1. **Storage.** The benchmark misreported its headline, and its D2/D3 projection data are invalid. 0001 never weighed the operational and supply-chain costs of embedded PostgreSQL.
2. **Joern.** Confirmations were accepted without negative testing, with shortest-path OR matching, and with pass-through semantics.
3. **Extraction gaps.** Module resolution was never planned, and the type gap has no permitted route.
4. **Semantics.** Undefined:
   - compliant-at-incomplete-coverage;
   - the standing-to-result rule;
   - the condition type.

   Inconsistent: quote standing. Not reproducible: the flow key.
5. **Contamination.** The OTel labels and the provider catalogue.
6. **Outcome logic.** An impossible floor, four unhandled outcome cases, and a veto finer than one item.
7. **Cost.** The $4 estimate was optimistic, and the cuts cannot absorb an overrun.
8. **Security.** Forgeable human decisions, the store inside the project folder, and repository exclusions hidden from coverage.
9. **Process.** The final consistency check of 2026-12-09 checked references, not meaning.

## 8. What the remediation keeps from the audit and what it rejects

**Accepted:** the remediation gate, narrowing to TypeScript, cutting GDPR to about five requirements, dropping runtime observation and the OTel demo, the experiments, and the security and documentation fixes.

**Rejected or changed** (reasons in decision 0014):
- deferring query re-execution;
- Technical facets as violation detectors;
- a static profile instead of business context;
- deferring the OS sandbox;
- replacing C with an ablation;
- n=3 everywhere;
- choosing SQLite or Opengrep before measuring;
- rewriting the combinators instead of defining the condition type and adding a lint.
