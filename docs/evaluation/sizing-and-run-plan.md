---
status: accepted (owner approved 2026-12-11 on #173)
date: 2026-12-11
ticket: "M0: sizing and run-plan document" (#173), spec #170, M0 #112
---

# Sizing and run plan for the evaluation

This document turns E5's per-investigation estimates (decision 0015 §5) and the staged run plan (`acceptance-criteria.md` §8) into the rule that sizes the private application. It also records the owner's decisions on the four figures that earlier decisions deferred to M0 (§7). It replaces the closed "Budget, run plan and private-application size" (#84) as the place where these figures are set.

It holds the rule only. **The private application's resulting size, and the investigation counts chosen for it, are recorded only in the private evaluation repository** (spec #170, story 50).

Marks: **[V]** verified (source named), **[A]** assumption, **[P]** proposal.

## 1. The ceiling is not an authorisation

- **About $78 is a ceiling,** not a budget to spend. It already includes the $15 reserve (`acceptance-criteria.md` §8) [V].
- **Every paid stage still needs the owner's explicit approval,** given separately for that stage (`AGENTS.md`; decision 0015 §5) [V].
- **0015's M4 cost re-estimate is still required before any paid work** (decision 0015, accepted risk 5). It replaces E5's partial-run estimates with D's own loop, and this rule is re-run with its figures (§8) [V].
- **Do not sacrifice meaningful investigation depth to fit the current preliminary estimate** (owner instruction, 2026-12-11, #173) [V].
- Nothing in this document approves a run, a purchase or a stage. No paid runs are authorised yet.

## 2. Inputs

| Input | Value | Source |
|---|---|---|
| Ceiling, total | $78 | `acceptance-criteria.md` §8 [V] |
| Reserve (one rerun after a fix), inside the ceiling | $15 | `acceptance-criteria.md` §8 [V] |
| Final D tuning on the development set, inside the ceiling | ≤ $12 | `acceptance-criteria.md` §8 [V] |
| **u**, E5's upper bound per D investigation | $1.18 | decision 0015 §5; the largest high-case estimate over E5's 16 valid runs is $1.175 (`FLOW-R2-H1`, `prototypes/investigation-cost/results/preliminary-2026-12-10.json`) [V] |
| E5's median per investigation, low and high case | $0.38, $0.85 | same file [V]; used only for the sensitivity in §5 |
| Largest whole-application scope E5 measured | 38,108 lines (R2, tests excluded, E5 §4 counting) | `prototypes/investigation-cost/frozen.lock.json` [V] |
| ρ, a rerun with caching on, as a share of an application analysis | 0.3 | E5 protocol §8.5, high corner [V] |
| a, investigations a change verification re-runs | 3 (at most the application analysis's own count) | E5 protocol §8.4: the high corner's minimum, and the fallback when the invalidated fraction is unmeasured, as it is (E5 stopped) [V] |

## 3. The sizing rule

### 3.1 Count in investigations

At the upper bound every D investigation costs u, so the API money left for D's stages is a number of investigations:

> **B = ⌊($78 − $15 reserve − $12 tuning) / u⌋ = ⌊$51 / $1.18⌋ = 43 investigations.**

Every D run in stages 1 to 3 is counted in investigations [P]:
- an application analysis on saas-starter costs **N_s**, and on the private application **N_p**;
- a scenario (task analysis plus change verification) costs **1 + min(a, N)**: one task-analysis investigation and the re-run of the affected investigations, where N is the subject's N_s or N_p;
- the caching-on rerun costs ⌈ρ · N_p⌉.

Pricing every investigation at u, rather than by type, is conservative: u is the most expensive valid run of any type, so no type multiplier is added on top [P].

### 3.2 D's stages must fit

From `acceptance-criteria.md` §8 [V], D's paid stages are:

| Stage | D's runs | Investigations |
|---|---|---|
| 1 | saas-starter profile 1, application analysis | N_s |
| 2 | private application, application analysis; saas-starter profile 2, application analysis; S1, S3, S6 on saas-starter; S2, S4, S5, S7 on the private application (`method.md` §3.4) | N_p + N_s + 3 · (1 + min(a, N_s)) + 4 · (1 + min(a, N_p)) |
| 3 | two more runs on the private application (consistency); full re-analysis without reuse for S2 and S4 (equivalence); a rerun with caching on | 4 · N_p + ⌈ρ · N_p⌉ |

**The rule [P]:** I_core, the sum of the right-hand column, must satisfy **I_core ≤ B**. N_p is the largest value that satisfies it with all seven scenarios. If that value is below what the private repository judges the specified application (`method.md` §3.2) needs, S3 and S5 are cut, as the last step of the cut order allows (§6), and N_p is recomputed. If it is still too small, no size fits, and the owner decides (§5).

Two further constraints keep u a bound [P]:
- **Scope.** The private application stays within the whole-application scope E5 measured (38,108 lines, counted as E5 §4 counts them). Beyond it, u is an extrapolation, not an observed bound.
- **Floor consistency.** N_s · u and N_p · u stay within the application-analysis cost cap (§7.1), so the plan does not budget for a run that fails its own floor.

### 3.3 What is funded from what is left

The arms below are not D's stages. They are funded only from B − I_core, in reverse cut order (§6), each at its upper-bound cost [P]:
1. **The latency comparison** (stage 4): C on API for S1 and S2, each capped with `--max-budget-usd` at D's scenario cost on that subject, with any overshoot recorded (`acceptance-criteria.md` §2). C's application analysis on API is not in it unless §7.3 funds it.
2. **C_api** (§7.4): an application analysis at ⌈1.5 · N_p⌉, then S2 and S7 at D's scenario cost (E5 protocol §8.5, high corner) [V for the multipliers].

Whatever does not fit is cut. A and C run on subscriptions (`acceptance-criteria.md` §1), so they use none of B.

### 3.4 Where the result goes

The private repository applies this rule when it specifies the application, and records there: the chosen size, N_s and N_p, and which steps of the cut order were taken. This document is not updated with them.

## 4. Worked arithmetic (public inputs only)

To show what the rule allows, here is the largest N_p for a few saas-starter counts N_s. Every figure comes from §2's public inputs; the chosen values are the private repository's.

| N_s | Scenarios | Largest N_p | I_core | Left of B = 43 |
|---|---|---|---|---|
| 1 | all 7 | 3 | 40 | 3 |
| 2 | all 7 | 2 | 36 | 7 |
| 3 | all 7 | 2 | 41 | 2 |
| 2 | 5 (S3, S5 cut) | 3 | 38 | 5 |
| 4 | 5 (S3, S5 cut) | 2 | 36 | 7 |

At N_s = 2 with all seven scenarios, the 7 investigations left pay for the latency comparison (6) and nothing of C_api (at least 3), so C_api is cut.

## 5. Finding: at E5's upper bound, the plan buys very few investigations per run

**The ~$78 plan, priced at u, pays for about 43 D investigations in total** [V: arithmetic in §3.1]. The staged plan spends them on about seven application analyses and seven scenarios. Each application analysis therefore gets **two to four investigations** (§4).

That is far below what E5's own count table assumed:
- E5 §8.3 counts 15 investigations for saas-starter's application analysis at the mid point, and 2K + 15 for an application of K components [V].
- At u, saas-starter's 15 alone cost $17.70 per application analysis: above the $8 cap, and more than a third of B.
- Under E5's own decision table (§9 row 5), no grid cell would fit. The result would be **K3**: reduce the objective set, then the owner's options.

The $8 cap points the same way. At u it allows six investigations per application analysis. At E5's high-case median ($0.85) it allows nine [V: arithmetic].

**Sensitivity** [V: arithmetic, same formula, N_s = 2]:

| Price per investigation | B | Largest N_p, all 7 scenarios | Largest N_p, S3 and S5 cut |
|---|---|---|---|
| u = $1.18 (upper bound) | 43 | 2 | 3 |
| $0.85 (E5 median, high case) | 60 | 5 | 7 |
| $0.38 (E5 median, low case) | 134 | 19 | 21 |

**Why this may be less severe than it looks** [A]. E5's proxy answered everything from raw code with Read, Grep and Glob. D starts from the deterministic layer's stored facts (M1 to M3), so an investigation should need to cover less than E5's types did. E5's count table may then overstate D's need. This is untested until M4.

**Options for the owner** (not decided here; none changes the cut order or the never-cut list; per the owner's 2026-12-11 instruction on #173, meaningful investigation depth is not sacrificed to fit the current preliminary estimate):
1. Accept a small investigation budget per run, and design D's investigation planner (M4) to cover an application analysis within it on top of the deterministic facts.
2. Size from the M4 re-estimate (§8). If D's real loop costs nearer E5's medians, the rule allows 5 to 21 investigations per run.
3. Buy more credits. `acceptance-criteria.md` §8 expects none, and a purchase is the owner's decision.
4. Change the shape of stage 3 (for example fewer D repeats, which are in neither the cut order nor the never-cut list). That is a design change and needs a decision record.

## 6. Cut order and never-cut list

The cut order and never-cut list of `acceptance-criteria.md` §8 are kept unchanged. C_api is placed before them, so it is cut first [V for §8's lists; P for C_api's place, as spec #170 story 48 asks]:

0. **C_api**, in two steps: first its S2 and S7, then its application analysis (§7.4).
1. The latency comparison.
2. C's repeats.
3. Scenarios S3 and S5.

**Never cut:**
- C versus D on the private application;
- S1, S2, S6 and S7;
- D's equivalence check.

Notes [V, from `acceptance-criteria.md` §1 and §8]:
- C runs on subscriptions, so cutting C's repeats saves subscription usage, not API credits. Only steps 0, 1 and 3 free investigations of B.
- Cutting the latency comparison cuts C's API runs only. The A baseline in stage 4 runs on subscriptions and is not cut with it.

**The E5 protocol's cut ladder is superseded.** E5 §9 row 5 cut S3 and S5 first (L1), then reduced C_api (L2), then dropped it (L3). That order is replaced by the one above, and the E5 protocol carries a dated note pointing here.

The stage-1 gate is kept: after the pilot, unit costs are recalibrated, and if the projected remainder exceeds the remaining credits less $10, cuts follow this order (`acceptance-criteria.md` §8) [V].

## 7. Decisions on the deferred items (approved 2026-12-11)

All four items below were approved by the owner on 2026-12-11 ([comment on #173](https://github.com/danielrispler/appintel/issues/173#issuecomment-7627371236)) [V], with the conditions recorded in §7.1, §7.2 and §10.

### 7.1 Cost caps: $8 per application analysis and $1 per task analysis as provisional targets

`acceptance-criteria.md` §4 left both caps provisional, to be confirmed or replaced from E5's unit costs.

**Decision [V]:** keep both ($8 per application analysis, $1 per task analysis, per run, for D and C alike per `acceptance-criteria.md` §4.1) as **provisional targets**, and **re-estimate them after M4** before any paid stage. **Budget exhaustion must be reported as incomplete coverage, never as a successful analysis.**

**Reasons:**
- A floor states what the product must achieve. Raising it to fit a pessimistic preliminary estimate would move the goalposts before D's real loop exists; keeping them as provisional targets preserves the discipline while deferring binding re-estimation to M4's measured costs.
- **$8.** At u it allows six investigations per application analysis, which is above any N_p the rule allows (§4). It therefore never binds before the budget does. E5's evidence does not contradict it.
- **$1.** E5's only task-analysis run cost $0.31 to $0.56 (`TASK-R1-M`, low and high case, medium effort) [V], inside $1.
- **Incomplete coverage on exhaustion.** Stopping early on a budget cap without finishing the planned investigations leaves coverage incomplete; reporting that as a successful analysis would hide missing checks.

**Risk:** at u, a single investigation costs $1.18, above $1. The $1 target therefore fails if D's task analysis needs more than one investigation, or if it costs what E5's most expensive run cost. E5 never ran a task analysis on R2, or at high effort. The M4 re-estimate re-checks both targets before any paid stage.

### 7.2 Evidence-quality sample size: up to 40 locators per run

`acceptance-criteria.md` §4.2 fixes the sample in M0, the same for every configuration.

**Decision [V]:**
- Sample **up to 40 cited locators per measured run**, or **all cited locators if fewer than 40 exist**, for every configuration that is scored on evidence quality.
- When a run cites more than 40 locators, the 40 are drawn uniformly at random, without replacement and with a recorded seed.
- When fewer than 40 exist, all are taken, the count is reported, and τ uses that count.

**Reasons:**
- **τ.** τ is the larger of 5 points and 200/n points (`acceptance-criteria.md` §5). At n = 40, 2 items equal 5 points, so the sample does not widen τ. A smaller n would: n = 20 gives 10 points, so Route 1(b)'s 10-point margin would no longer be enough on its own.
- **The floor stays readable.** The ≥ 0.90 floor means at most 4 unsupported locators of 40.
- **The cost is labelling, not API.** Labelling runs on the Codex and Antigravity subscriptions, with the owner sampling (`method.md` §3.1). For example, three C runs, three D runs, one A run and one C_api run come to 320 judgements.

**Limit:** at p = 0.90 the binomial standard deviation on 40 is about 4.7 points. That is reported as `acceptance-criteria.md` §9 requires, with no claim of significance.

### 7.3 C's application-analysis latency on API: not funded, so latency leaves Route 2

`acceptance-criteria.md` §5 makes Route 2's latency alternative depend on funding C's application analysis on API.

**Decision [V]:** do not fund it. Route 2 keeps only its cost alternative. Stage 4's C-on-API runs for S1 and S2 stay in the plan as information, in their place in the cut order, funded only from what is left (§3.3).

**Reasons:**
- **It would take a large share of the budget.** C's application analysis on API is bounded only by the $8 cap, and `--max-budget-usd` can overshoot. That is about seven of B's 43 investigations, taken straight from N_p or from the scenarios.
- **The plan already ranks latency lowest** of the cuts that save API money.
- **One run decides little.** A single C run gives no spread, and latency already carries comparability caveats (§2 there).

**Consequence:** Route 2 holds only on cost. A D that is faster than C but not cheaper cannot take Route 2.

### 7.4 C_api's stage: a final stage, run last, cut first

The staged plan left C_api's stage to #84.

**Decision [V]:**
- **C_api runs as stage 5, after stage 4.** It runs on the private application, with D's frozen, hashed instruction base (`method.md` §5.4): one application analysis, then S2 and S7.
- **It runs only if the credits left after stages 1 to 4 cover its upper-bound cost (§3.3), without touching the reserve.** The cost is checked separately for its application analysis and for its S2 and S7.
- **It is cut first** (§6): first its S2 and S7, then its application analysis.

**Reasons:**
- It enters no floor, route or outcome (`method.md` §5.4), so it is the least important arm. Running it last spends measured remainders, not projections, on it.
- Keeping its application analysis before its scenarios keeps the attribution that `method.md` §5.4 is for, if only part fits.

**Cost of the choice:** its runs come later than D's stage-2 run, so model-pin drift is possible. The model ID is pinned and recorded per run, and a changed pin makes the comparison void, not adjusted.

## 8. Before any paid stage

1. **The M4 re-estimate** (decision 0015, accepted risk 5) gives a new per-investigation upper bound from D's own loop.
2. **The rule is re-run** with it.
   - The application is already frozen in M0, so its size does not change.
   - A higher bound is absorbed by the cut order (§6). A lower one restores cut items in reverse order.
3. **The owner approves each paid stage separately** (§1).
4. **Each run's record** goes into the private MANIFEST's runs table (spec #170, stories 35 and 36).

## 9. Remaining uncertainty

- **u comes from a stopped experiment:** 16 of 30 planned runs, on two public repositories, through subscription Claude Code as a proxy for D. There was no independent review, and the target precision was about ±30% (E5 protocol §11; decision 0015 §5) [V].
- **u is the maximum of 16 runs, not a statistical bound.** One INV run on R2 at medium effort already reached $1.16. A high-effort run there was never measured [V].
- **E5 did not measure a, ρ or the four unsampled requirements.** They take E5's predeclared high-corner values [V].
- **The worked figures in §4 and §5 assume the stage shapes of `acceptance-criteria.md` §8 as they stand** [A].
- **How many investigations the private application needs is unknown until D's planner exists (M4)** [A]. The private repository's judgement in §3.2 rests on E5's proxy.

## 10. Owner approval

**Approved on 2026-12-11** ([comment on #173](https://github.com/danielrispler/appintel/issues/173#issuecomment-7627371236)) [V]:
- All four items in §7 approved.
- Cost caps ($8 and $1) are provisional targets, re-estimated after M4; budget exhaustion must be reported as incomplete coverage, not successful analysis.
- Evidence-quality sample: up to 40 cited locators per run, or all if fewer exist.
- Meaningful investigation depth is not to be sacrificed to fit the current preliminary estimate.
- No paid runs are authorised yet.
