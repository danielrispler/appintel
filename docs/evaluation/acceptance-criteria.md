---
status: accepted
date: 2026-12-09
ticket: "Acceptance criteria and the kill rule" (#18)
decision: 0012
---

# Acceptance criteria, outcomes and the evaluation run plan

These criteria are fixed before implementation. Subjects, ground truth and configurations come from `docs/evaluation/method.md` (decision 0009).

> **Amended 2026-12-11 (decision 0016, #174).** "Fixed before implementation" is read as fixed before the dataset's freeze and before AI-layer tuning (decision 0015 §7). The sandbox gate is not conditional: decision 0015 §4 folded E4 into M1, so the sandbox-dependent security tests (2, 3, 10 and the sandboxed-probe clause of test 1) apply. Pointers to #84 now point to #112 and `docs/evaluation/sizing-and-run-plan.md`; the dated notes of 2026-12-10 keep their original pointers.

> **Changed 2026-12-10 (decision 0014, #83).** Corrected from `docs/reviews/2026-12-10-audit-assessment.md` §5:
> - floors are ratios of the scenarios measured, and C has its own floors (§4);
> - the tolerance is max(5 points, 2 items) (§5);
> - the outcome table is evaluated in order and ends in a default row (§6);
> - A and C receive the facet semantics, and the harness approves each profile (§2);
> - the extraction gate names the TypeScript fact classes (§3);
> - the run plan loses OTel and gains the C_api arm, and its figures now belong to "Budget, run plan and private-application size" (#84) (§8).
>
> C_api (`method.md` §5.4) enters no floor, route or outcome.

## 1. Where each run executes

| Work | Runs on | Why |
|---|---|---|
| **D, full AppIntel**, every measured run | **API credits** through AppIntel's own client | It is genuine end-to-end engine validation. The production integration is unchanged |
| **A and C baselines** | **Subscription-authenticated Claude Code**, headless (`claude -p`) | This is the official CLI and the user's own evaluation work, with no credential handling of ours |
| Prompt development and reasoning experiments | Subscription Claude Code calling AppIntel's deterministic CLI (the same CLI that C uses), plus mock clients and recorded responses | It is free and close to D's loop |
| Final tuning of D's prompts on the development set (changed 2026-12-10, #83: was juice-shop) | API credits, a small capped amount | Only D's real client shows D's behaviour |
| **C_api attribution arm** (`method.md` §5.4; added 2026-12-10, #83) | API credits through D's client, only after budget approval in #112 | It is D's harness without D's architecture |
| Label drafting, cross-checks, the free-text guidance judge | Codex and Antigravity subscriptions | They are a different model family (0009) |
| Scoring | Deterministic scorer | No model involved |

**Terms.** Anthropic requires API keys for products built on its models, and does not allow subscription logins to be routed on behalf of other users. Its terms say subscription limits assume "ordinary, individual usage of Claude Code".
- AppIntel itself therefore never uses subscription credentials. Baseline and development runs use the official CLI, logged in as the user, for the user's own work.
- Volume stays modest and is spread over days.
- If subscription limits or terms prevent it, the baselines move to API credits. The cost, and whether it fits, are set in #112 (changed 2026-12-10, #83: the earlier "about $40 more" does not fit $99 beside the run plan, audit assessment §5).
- Credentials are never extracted, and no API is reverse-engineered.

## 2. Fairness under mixed authentication

- **Model parity.**
  - A, C, C_api and D use the same main model, pinned by full ID (`--model` for A and C), with the same effort setting.
  - Claude Code may run its own subagents on other models. Each such run's `modelUsage` records this, and their tokens count toward C's cost.
  - The Claude Code version is pinned and recorded.
- **Cost parity.** Every configuration's cost is computed by one formula: **tokens per model × the API list price, including cache read and write rates.**
  - This applies to C's subscription runs and to D's API runs alike.
  - Reports label it **"equivalent list-price cost (estimated)"**.
  - D's **actual billed** amount is reported separately.
  - Claude Code's `total_cost_usd` is a client-side estimate; it is recorded but not used.
- **Budget parity.** C's cap is enforced with `--max-budget-usd` and `--max-turns`. The cap is approximate and spend can overshoot it, so any overshoot is recorded. D's cap is enforced by its own budget rules (0004).
- **Latency is not comparable across authentication paths,** because subscription traffic may be queued or throttled differently. C's subscription latency is reported but flagged. A latency comparison between C and D uses a small set of C runs on API credits (stage 4).
- **A capable baseline.**
  - C keeps a persistent workspace per subject (its notes, its own exports, a `CLAUDE.md`), and may resume its application-analysis session with `--resume` for task analysis and change verification.
  - When a session is resumed, earlier spend is subtracted from the totals, so each workflow counts only its own tokens.
  - C has read-only access to the subject through `--tools` and `--disallowedTools`, sandboxed to the subject and its workspace.
  - **Clean starts** (changed 2026-12-10, #83). The workspace and sessions persist only inside one lifecycle. Each independent replicate and each profile starts C, and every other configuration with persistence, from the same clean state (`method.md` §5.2).
- **Reproducibility.** A run interrupted by a rate limit is discarded and rerun, and the discard is recorded. Each run records the model ID, Claude Code version, prompt hash, dataset version and the authentication path.
- **Assumption:** the same model serves the same results through the subscription and the API. Nothing found contradicts it. It is recorded, not tested.
- **One instruction base for the API arms** (changed 2026-12-10, #83). C_api and D share one bound, hashed instruction base, and D's additions are listed and hashed separately (`method.md` §5.4).
- **The same semantics for everyone** (changed 2026-12-10, #83). A, C and C_api receive the export schema with its documentation, including the facet semantics: what unknown, needs review and coverage mean (`docs/knowledge/verification.md` §3.8) and when each check may report violated (`method.md` §3.5). D has them built in. Without this, a baseline that reports violated where no automated run may would be scored wrong for not knowing the rules.
- **Profile approval is a recorded setup step** (changed 2026-12-10, #83). Before B's or D's first run on each subject profile, the evaluation harness ingests the profile and writes its approved context hash into that configuration's trusted configuration and records the step and the hash in the run record (`method.md` §3.3). Without it, B's and D's documentation facets would all be unknown, and the applicability gate below could not pass.

## 3. Engineering gates (deterministic, free, before any paid stage)

| Gate | Threshold |
|---|---|
| Security tests (0008) | Every applicable test of the amended suite: 17 tests (`docs/architecture/threat-model.md` §10). Tests 2, 3 and 10, and the sandboxed-probe clause of test 1, need the sandbox and always apply (amended 2026-12-11, decision 0016: decision 0015 §4 folded E4 into M1; was conditional on E4, #81). The gate record states which tests applied and why. *Changed 2026-12-10 (#83): was 11 of 11* |
| Extractor accuracy, supported capabilities, on subjects, **per fact class** (changed 2026-12-10, #83). The classes are E2's gated classes (`docs/prototypes/static-analysis-e1-e2-protocol.md` §6, PR #92): route handlers (Next.js App Router `route.ts`, and Express including mount prefixes); server actions, including wrapped ones; ORM query sites with their Prisma model or Drizzle table; environment keys; outbound calls, including SDK construction such as `new Stripe()`; cross-file call edges; import resolution through aliases, `baseUrl`, re-exports, renamed defaults, `.js` to `.ts` and workspace packages | Precision ≥ 0.90, recall ≥ 0.80, for each class. Scored against M0's complete roster of the class within each subject's declared scoring scope (`method.md` §3.5), with precision over the extractor's own items in that scope. The gate passes when every measurable class meets the thresholds. A class with no labelled items in scope on any subject is reported as **not measurable**, never as passed, and leads to the named inconclusive "extraction class <c> not measurable" (§6), not to a gate failure |
| Held-out framework patterns, per fact class | One-sided: held-out precision and recall each at most 10 points below the subject score. *Changed 2026-12-10 (#83): was "within 10 points", which failed an extractor that did better held out* |
| Invariants | Zero tolerance: no verified claim resting on AI evidence alone; no documentation gap reported as a violation; a coverage statement on every negative claim |
| Documentation facet | 100% of the profiles' deliberate gaps surface as unknown with a question. The gaps come only from the documentation checks of the five PoC requirements (`method.md` §3.3). *Changed 2026-12-10 (#83): the gaps for requirements 4 and 10 are dropped; requirement 6's omitted recipient is scored in its technical check* |
| Applicability across profiles | 100% of the expected differences between saas-starter's two profiles |

## 4. Floors for D

These apply on the evaluation set, scored on constructed facts unless noted.

| Dimension | Floor |
|---|---|
| Flows and inventory | Recall ≥ 0.70, precision ≥ 0.80 |
| Architecture | Recall ≥ 0.80, precision ≥ 0.85 |
| Technical facet | Agreement ≥ 0.75 |
| Task analysis | Relevant-requirement recall ≥ 0.80 and **precision ≥ 0.70**; acceptance criteria on the right entities: recall ≥ 0.75 and **precision ≥ 0.75** |
| Change verification | Refactor trap: zero flips; expected changes found (`method.md` §3.4: per item, on each scenario's frozen base) in all but one of the N non-trap scenarios actually measured (N − 1 of N when N ≥ 4; all of them when N < 4); S7's three groups correct. *Changed 2026-12-10 (#83): was "5 of the 6 other scenarios", which cutting S3 and S5 made impossible* |
| Evidence quality | ≥ 0.90 of cited locators support their claims (sampled) |
| Incremental | Equal to full re-analysis, or every difference explained; cost ≤ 50% of full re-analysis |
| **Latency** (D on API, knowledge warm), **per run** | Each task analysis ≤ 3 min; each change verification ≤ 5 min; each application analysis ≤ 45 min |
| Cost (equivalent list price), **per run** | Each application analysis ≤ $8; each task analysis ≤ $1 |
| D versus B | Never below B's precision on architecture and flows |

**Cost and latency floors apply per run** (changed 2026-12-10, #83). Every measured run of the workflow must meet its own cap, for D and C alike. Sums and medians are reported, not gated. The cost caps above ($8 and $1) are **provisional through #112**, which sets them from E5's unit costs. They bind D's and C's floors only once #112 confirms or replaces them.

### 4.1 Floors for C

> **Added 2026-12-10 (decision 0014, #83).** The fallback outcome asked whether C "meets D's floors", but some of D's floors use quantities only D has.

| D's floor | For C |
|---|---|
| Flows and inventory, architecture, technical facet, task analysis, change verification, evidence quality | The same thresholds, on the same scenarios measured |
| Incremental | Not applicable: C has no incremental mode. Its change-verification cost is reported |
| Latency (D on API, knowledge warm) | Not a floor for C: its subscription latency is not comparable (§2). Reported, and flagged |
| Cost (equivalent list price) | The same caps, per run, on C's equivalent list-price cost |
| D versus B | C versus B: never below B's precision on architecture and flows |

### 4.2 Denominators and aggregation

> **Added 2026-12-10 (decision 0014, #83).** These are frozen before scoring, and they apply to the floors, the routes and τ alike.

- **Recall** = gold items matched / gold items within the scoring scope.
- **Precision** = the configuration's predictions that match / that configuration's own predictions within the scoring scope. Predictions outside the scope, non-scoring entries and acceptable alternatives are handled as `method.md` §3.5 sets out.
- **Technical-facet agreement** = checks whose value is admissible / checks scored (§3.8 of `docs/knowledge/verification.md`).
- **Evidence quality** = sampled locators that support their claims / locators sampled. The sample size is fixed in M0 and is the same for every configuration.
- **Zero denominators.**
  - No gold items in scope: the metric is **not measurable** on that subject.
  - No predictions: precision counts as 0. A configuration cannot meet a precision floor by reporting nothing.
- **Aggregation.**
  - **The primary subject decides.** Dimensions 1 to 4 and 7 (`method.md` §2.1), consistency and every floor or route on them are decided on the private application. saas-starter's scores on them are reported separately, per profile, and decide nothing.
  - **Scenario-based dimensions** (task analysis and change verification) pool every measured scenario, whichever subject holds it. Their per-subject split is reported.
  - **Cost and latency:** floors are per run (§4). Routes 1(d) and 2 compare sums over the same measured workflows for both configurations.
  - A deciding metric that is not measurable on its deciding set leaves the comparison unmeasured (named inconclusive, §6).

## 5. When D justifies itself over C

**The tolerance τ** (changed 2026-12-10, decision 0014, #83). For each accuracy dimension, τ is the larger of 5 points and 2 items, where 2 items is 200/n points and n is the size of the gold denominator on the deciding set (§4.2): gold items for recall and precision alike, scenarios for scenario-based dimensions, and the fixed sample size for evidence quality. It replaces the flat 5 points, which was finer than one item (one scenario is about 14 points). On the private application, where both configurations have three runs, they are compared by the median of their runs, and τ is widened to the larger spread (highest minus lowest) of either configuration's three runs.

**Route 1, quality.** D wins at least two of four axes, and is never worse than C by more than τ on any accuracy dimension:
- **(a) Accuracy:** on flows plus inventory, measured on constructed facts, D's recall or precision is at least 10 points above C's.
- **(b) Evidence quality:** D is at least 10 points above C.
- **(c) Consistency:** D's claim-set Jaccard across repeats is at least 0.15 above C's.
- **(d) Lifecycle cost:** D's task analysis plus change verification costs at most 50% of C's.

A margin on axis (a) or (b) counts only when it also exceeds τ.

**Route 2, operational.** D is not worse than C by more than τ on any accuracy dimension (one-sided; changed 2026-12-10, #83: was "within τ", which rejected a D that was better), and for the full lifecycle (application analysis, task analysis, change verification) one of these holds:
- equivalent list-price cost is at most 50% of C's;
- latency, measured on the comparable API runs, is at most 50% of C's.

**The latency alternative needs C's application-analysis latency on API,** which the run plan did not measure: stage 4 ran C on API for task analysis and change verification only. It is added to the latency comparison as a budget item for #112. If #112 does not fund it, latency is dropped as a Route 2 alternative, and only cost remains.

## 6. Outcomes

> **Changed 2026-12-10 (decision 0014, #83).** The rows are evaluated in order and the first that holds is the outcome. The first three rows dispose of gate results. Every row after them applies only when every gate passes (§3). The last row is the default: before, four combinations matched no row (audit assessment §5). "C meets D's floors" became C's own floors (§4.1), and "observed run-to-run variation" became τ (§5).

| Outcome | When | What follows |
|---|---|---|
| *Not an outcome:* fix and rerun | A gate fails, or an invariant breaks, for the first time | The fix is made, then the stage is rerun once. No later row is evaluated |
| **Inconclusive, named cause** | The same gate fails again: "gate failed twice: <gate>" | As in the named-cause row below |
| **Inconclusive, named cause** | A gated extraction class is not measurable (§3): "extraction class <c> not measurable" | As in the named-cause row below |
| **Inconclusive, named cause** | Every gate passes, and budget cuts left a deciding comparison unmeasured, or a named implementation blocker prevented a fair measurement | Only one focused follow-up experiment. It states the question it settles, its cost and its stopping rule, and needs the user's explicit approval |
| **Continue** | Gates pass, D meets its floors, and Route 1 or Route 2 holds | Build on the architecture |
| **Fall back to "Claude with tools"** | C meets its floors (§4.1), and neither route holds | The deterministic layer, GDPR pack, verification and evidence are offered as tools to a coding agent. Orchestration is reduced to what those tools need |
| **Stop** | Neither C nor D meets the floors on flows and the technical facet | Record the finding |
| **Continue, floors only** | D meets all its floors, C misses its own (§4.1), and neither route holds. *Decided by the owner on 2026-12-10 (#83): the floors are absolute minimum quality, so if the realistic alternative cannot reach them and AppIntel can, building AppIntel is justified* | Build on the architecture |
| **Inconclusive, otherwise** | Any other combination, including margins inside τ | As above. The report names the combination |

**Gate results are disposed of first** (the first three rows). A first failure is not an outcome; a second failure of the same gate is a named inconclusive.

**A compared with C** is reported for information only.

## 7. Independence of held-out and evaluation data

- **Held-out patterns and evaluation subjects** live in the private evaluation repository. Implementing agents never see them (0009).
- **The first score on each is the headline.** If a gate fails and is fixed, the rerun's score is reported beside the first one and labelled. Only general fixes are allowed, never a fix aimed at a specific pattern.
- **A, C, C_api and D prompts** are tuned only on the development set (`method.md` §1: the E1/E2 corpus and juice-shop), with equal effort, then frozen and hashed before the pilot. *Changed 2026-12-10 (#83): was juice-shop alone.*
- **The OTel demo is quarantined** (decision 0014). Its committed labels are never evaluation ground truth and are used only as development material, so no OTel score exists to be a headline.

## 8. The staged run plan

> **Changed 2026-12-10 (decision 0014, #83).** Every dollar figure, unit cost, turn cap and stage size in this section is superseded by "Budget, run plan and private-application size" (#84), which sets them from E5's measurements. The audit assessment (§5) recomputed the application-analysis cost at $4–22, about $9 at the mid case, so stages 1–4 as listed do not fit $99. #83 changed only what the stages contain:
> - the OTel subset is removed from stage 2 and from the cut order;
> - the C_api arm (`method.md` §5.4) is added, and #84 places it in a stage and in the cut order;
> - no memorisation probe is planned (`method.md` §7).
>
> The figures below are kept for history.

Unit costs are assumptions, replaced by the pilot's measured usage:
- D application analysis: about $4 (superseded: #112);
- D task analysis plus change verification per scenario: about $1.50 (superseded: #112).

| Stage | What | API (billed) | Subscription |
|---|---|---|---|
| Development | Mocks, recorded responses, deterministic tests; prompt experiments on subscription Claude Code; **final D tuning on the development set** | ≤ $12 | prompt work for A, C and D |
| 0 | B on every subject and held-out pattern; D deterministic-only; security tests; scorer self-tests | $0 | |
| 1 | **Pilot:** saas-starter profile 1, application analysis | D ≈ $4 | A, C |
| | *Gate: recalibrate unit costs; if the projected remainder exceeds the remaining credits less $10, cut per the order below* | | |
| 2 | **C versus D, core:** application analysis on the private application; saas-starter profile 2; all 7 scenarios (task analysis plus change verification) | D ≈ $22 (superseded: #112) | C |
| (#112) | **C_api** (added 2026-12-10, #83; allocation provisional and its stage set in #84): one application analysis on the private application, plus S2 and S7, only if #112 approves its budget | #112 | |
| 3 | **Consistency, reuse, equivalence:** 2 more D runs and 2 more C runs on the private application, caching off; a D rerun with caching on; D full re-analysis without reuse for S2 and S4 | D ≈ $17 | C |
| 4 | **Latency comparison:** C on API for S1 and S2 (task analysis plus change verification), plus C's application analysis on API (added 2026-12-10, #83; budget item for #84, §5); A baseline on all subjects and on S1, S2 and S7 | ≈ $8 | A |
| | Reserve: one rerun after a fix | $15 | |
| | **Total** | **≈ $78 of the $99 available** | |

- **No additional credits are expected.** A purchase is requested only if the pilot shows unit costs above about 1.3 times the estimate, and every paid stage still needs explicit approval.
- **Cut order if needed** (changed 2026-12-10, #83: the OTel subset is removed; #84 places C_api):
  1. the latency comparison;
  2. C's repeats;
  3. scenarios S3 and S5.
- **Never cut:**
  - C versus D on the private application;
  - S1, S2, S6 and S7;
  - D's equivalence check.

## 9. Reporting

- **Single runs.** Every cell is a single run, except the consistency subject. The margins of 10 points or more reflect that, and the report claims no statistical significance.
- **Statistical limits** (changed 2026-12-10, decision 0014, #83).
  - Every margin is reported with the item counts behind it and with τ.
  - Three runs on the private application give a spread, not a confidence interval.
  - saas-starter is public and probably memorised, so its numbers are reported apart from the private application's. The comparison between D and C there is read with that in mind.
  - C_api's comparisons are single runs, reported for attribution only.
- **Breakdowns.** Results are reported:
  - per subject;
  - by subset: public, mutated, private;
  - by ground-truth provenance;
  - with the development set excluded.
- **Cost columns:** equivalent list-price cost for every configuration; D's billed cost; the authentication path of each run.
- **Legal accuracy** is evaluated separately, after the professional review. It plays no part in these outcomes.
