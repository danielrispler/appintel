---
status: accepted
date: 2026-12-09
ticket: "Acceptance criteria and the kill rule" (#18)
decision: 0012
---

# Acceptance criteria, outcomes and the evaluation run plan

These criteria are fixed before implementation. Subjects, ground truth and configurations come from `docs/evaluation/method.md` (decision 0009).

## 1. Where each run executes

| Work | Runs on | Why |
|---|---|---|
| **D, full AppIntel**, every measured run | **API credits** through AppIntel's own client | It is genuine end-to-end engine validation. The production integration is unchanged |
| **A and C baselines** | **Subscription-authenticated Claude Code**, headless (`claude -p`) | This is the official CLI and the user's own evaluation work, with no credential handling of ours |
| Prompt development and reasoning experiments | Subscription Claude Code calling AppIntel's deterministic CLI (the same CLI that C uses), plus mock clients and recorded responses | It is free and close to D's loop |
| Final tuning of D's prompts on juice-shop | API credits, a small capped amount | Only D's real client shows D's behaviour |
| Label drafting, cross-checks, the free-text guidance judge | Codex and Antigravity subscriptions | They are a different model family (0009) |
| Scoring | Deterministic scorer | No model involved |

**Terms.** Anthropic requires API keys for products built on its models, and does not allow subscription logins to be routed on behalf of other users. Its terms say subscription limits assume "ordinary, individual usage of Claude Code".
- AppIntel itself therefore never uses subscription credentials. Baseline and development runs use the official CLI, logged in as the user, for the user's own work.
- Volume stays modest and is spread over days.
- If subscription limits or terms prevent it, the baselines move to API credits; that costs about $40 more, estimated.
- Credentials are never extracted, and no API is reverse-engineered.

## 2. Fairness under mixed authentication

- **Model parity.**
  - A, C and D use the same main model, pinned by full ID (`--model`), with the same effort setting.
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
- **Reproducibility.** A run interrupted by a rate limit is discarded and rerun, and the discard is recorded. Each run records the model ID, Claude Code version, prompt hash, dataset version and the authentication path.
- **Assumption:** the same model serves the same results through the subscription and the API. Nothing found contradicts it. It is recorded, not tested.

## 3. Engineering gates (deterministic, free, before any paid stage)

| Gate | Threshold |
|---|---|
| Security tests (0008) | 11 of 11 |
| Extractor accuracy, supported capabilities, on subjects | Precision ≥ 0.90, recall ≥ 0.80 |
| Held-out framework patterns | Within 10 points of the subject scores |
| Invariants | Zero tolerance: no verified claim resting on AI evidence alone; no documentation gap reported as a violation; a coverage statement on every negative claim |
| Documentation facet | 100% of the profiles' deliberate gaps surface as unknown with a question |
| Applicability across profiles | 100% of the expected differences between saas-starter's two profiles |

## 4. Floors for D

These apply on the evaluation set, scored on constructed facts unless noted.

| Dimension | Floor |
|---|---|
| Flows and inventory | Recall ≥ 0.70, precision ≥ 0.80 |
| Architecture | Recall ≥ 0.80, precision ≥ 0.85 |
| Technical facet | Agreement ≥ 0.75 |
| Task analysis | Relevant-requirement recall ≥ 0.80 and **precision ≥ 0.70**; acceptance criteria on the right entities: recall ≥ 0.75 and **precision ≥ 0.75** |
| Change verification | Refactor trap: zero flips; expected flips found in ≥ 5 of the 6 other scenarios; S7's three groups correct |
| Evidence quality | ≥ 0.90 of cited locators support their claims (sampled) |
| Incremental | Equal to full re-analysis, or every difference explained; cost ≤ 50% of full re-analysis |
| **Latency** (D on API, knowledge warm) | Task analysis ≤ 3 min; change verification ≤ 5 min; application analysis ≤ 45 min per subject |
| Cost (equivalent list price) | Application analysis ≤ $8 per subject; task analysis ≤ $1 |
| D versus B | Never below B's precision on architecture and flows |

## 5. When D justifies itself over C

**Route 1, quality.** D wins at least two of four axes, and is never more than 5 points worse than C on any accuracy dimension:
- **(a) Accuracy:** on flows plus inventory, measured on constructed facts, D's recall or precision is at least 10 points above C's.
- **(b) Evidence quality:** D is at least 10 points above C.
- **(c) Consistency:** D's claim-set Jaccard across repeats is at least 0.15 above C's.
- **(d) Lifecycle cost:** D's task analysis plus change verification costs at most 50% of C's.

**Route 2, operational.** D's accuracy is within 5 points of C's on every accuracy dimension, and for the full lifecycle (application analysis, task analysis, change verification) one of these holds:
- equivalent list-price cost is at most 50% of C's;
- latency, measured on the comparable API runs, is at most 50% of C's.

## 6. Outcomes

| Outcome | When | What follows |
|---|---|---|
| **Continue** | Gates pass, D meets its floors, and Route 1 or Route 2 holds | Build on the architecture |
| **Fall back to "Claude with tools"** | C meets D's floors, but neither route holds | The deterministic layer, GDPR pack, verification and evidence are offered as tools to a coding agent. Orchestration is reduced to what those tools need |
| **Stop** | Neither C nor D meets the floors on flows and the technical facet | Record the finding |
| **Inconclusive** | Margins sit inside the observed run-to-run variation; budget cuts left a deciding comparison unmeasured; or a named implementation blocker prevented a fair measurement | Only one focused follow-up experiment. It states the question it settles, its cost and its stopping rule, and needs the user's explicit approval |

**Not an outcome:** a failed gate or a broken invariant. The fix is made, then the stage is rerun once.

**A compared with C** is reported for information only.

## 7. Independence of held-out and evaluation data

- **Held-out patterns and evaluation subjects** live in the private evaluation repository. Implementing agents never see them (0009).
- **The first score on each is the headline.** If a gate fails and is fixed, the rerun's score is reported beside the first one and labelled. Only general fixes are allowed, never a fix aimed at a specific pattern.
- **A, C and D prompts** are tuned only on juice-shop, with equal effort, then frozen and hashed before the pilot.

## 8. The staged run plan

Unit costs are assumptions, replaced by the pilot's measured usage:
- D application analysis: about $4;
- D task analysis plus change verification per scenario: about $1.50.

| Stage | What | API (billed) | Subscription |
|---|---|---|---|
| Development | Mocks, recorded responses, deterministic tests; prompt experiments on subscription Claude Code; **final D tuning on juice-shop** | ≤ $12 | prompt work for A, C and D |
| 0 | B on every subject and held-out pattern; D deterministic-only; security tests; scorer self-tests | $0 | |
| 1 | **Pilot:** saas-starter profile 1, application analysis | D ≈ $4 | A, C |
| | *Gate: recalibrate unit costs; if the projected remainder exceeds the remaining credits less $10, cut per the order below* | | |
| 2 | **C versus D, core:** application analysis on the OTel subset and the private application; saas-starter profile 2; all 7 scenarios (task analysis plus change verification) | D ≈ $22 | C |
| 3 | **Consistency, reuse, equivalence:** 2 more D runs and 2 more C runs on the private application, caching off; a D rerun with caching on; D full re-analysis without reuse for S2 and S4 | D ≈ $17 | C |
| 4 | **Latency comparison:** C on API for S1 and S2 (task analysis plus change verification); A baseline on all subjects and on S1, S2 and S7 | ≈ $8 | A |
| | Reserve: one rerun after a fix | $15 | |
| | **Total** | **≈ $78 of the $99 available** | |

- **No additional credits are expected.** A purchase is requested only if the pilot shows unit costs above about 1.3 times the estimate, and every paid stage still needs explicit approval.
- **Cut order if needed:**
  1. the latency comparison;
  2. C's repeats;
  3. scenarios S3 and S5;
  4. the OTel subset.
- **Never cut:**
  - C versus D on the private application;
  - S1, S2, S6 and S7;
  - D's equivalence check.

## 9. Reporting

- **Single runs.** Every cell is a single run, except the consistency subject. The margins of 10 points or more reflect that, and the report claims no statistical significance.
- **Breakdowns.** Results are reported:
  - per subject;
  - by subset: public, mutated, private;
  - by ground-truth provenance;
  - with the development set excluded.
- **Cost columns:** equivalent list-price cost for every configuration; D's billed cost; the authentication path of each run.
- **Legal accuracy** is evaluated separately, after the professional review. It plays no part in these outcomes.
