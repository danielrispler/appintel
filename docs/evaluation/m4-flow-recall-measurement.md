# M4: can investigations make up for low dataflow recall?

> **Amended 2026-12-17 (decision 0018).**
> - **The open question of §2 is answered:** a path check over Oxc may raise an AI-found flow to supported, if it passes its own gate on a separate sealed set before this measurement runs.
> - **Subscription results are preliminary.** The outcome of §4 is final only after D's own client has run with the same frozen prompts and checks, in an approved paid stage. Each task gets one scored subscription run and one scored D run, with no tuning on the 94 between them. Without the D run the report says "preliminary, D not measured".

Status: accepted, thresholds included (owner, 2026-12-15). Ticket: #193, part of #113. Not run: M4 does not exist yet.

## 1. The risk

**Low dataflow recall is a major risk to the PoC.**

- **Opengrep credits almost no flows on new code:** 1 of 53 on ecom, chadnext and skateshop, and 2 of 12 on the repositories its rules were written on (verified, #190 and #75).
- **The cheap fixes failed.** Chaining (#108) and exact-position rules (#190) both confirmed false flows. Opengrep experiments have stopped, and the engine is unchanged.
- **The loss starts before Opengrep.** On ecom the candidate generator proposes no flow at all (verified, `docs/planning/m2-exit-report.md` §3).
- **What it threatens:** D's floor for flows and inventory is recall 0.70 (`acceptance-criteria.md` §4). If neither C nor D meets the floors on flows and the technical facet, the outcome is **Stop** (§6 there). Transfers, recipients and personal data in logs will often stay unknown.

M4 is the remaining chance to recover these flows. This document fixes how that is measured.

## 2. What the current rules allow

An investigation can read the code and propose a flow with cited evidence. It cannot establish one:

- An AI conclusion enters as **proposed**. It becomes **supported** only when a non-AI check confirms that the evidence exists and is relevant (decision 0002, rule 2).
- For a flow, the only such check today is an anchored Opengrep trace. Every other candidate becomes an open question (verified, `add_flows` in `crates/appintel/src/analysis.rs`).
- A proposed claim counts as neither present nor absent, so the requirement that needs it stays unknown (`docs/knowledge/verification.md` §3.7).

**So M4 could find most flows and still change no result.** The measurement therefore counts finding and establishing separately.

**Open question for M4's spec:** which second non-AI check, if any, may raise a flow to supported. One candidate is to read back every step the investigation cites and require each step to join the next through the structural index. That is a proposal. It needs its own decision, and it has to pass the negatives in §3 like everything else. Reading the cited lines back is not enough, because a quote that merely exists does not support a claim.

## 3. What is measured

**Labelled set:** the 94 development flows of #190: 53 whole positives, 13 halves of client-server pairs and 28 negatives. `prototypes/static-analysis/arms/e1/ep/fresh.py` rebuilds them from the label folder, which stays outside the repository (`gold.jsonl` SHA-256 `cb31e673…f830`).

**Prompts are tuned on the 22 tuning candidates only,** then frozen and hashed. The 94 are not opened for prompt work. Each task then gets one scored run.

| Task | Input | What it shows |
|---|---|---|
| **A. Confirm** | Each flow's two ends, without its label | Whether an investigation tells real flows from false ones |
| **B. Discover** | `analyze` on ecom, chadnext and skateshop, with no hints | Whether the whole pipeline finds the labelled flows unaided |

**Stages counted, for every labelled flow,** so a loss shows where it happens:
1. the candidate generator or an investigation raised it;
2. it is at least proposed;
3. it is supported or better;
4. a requirement result used it.

Also reported: false flows at each stage and their labels' strata, the share of cited locators that support their claim, flows left unknown and why, and cost per flow. Task B reports recall only, because unlabelled flows it finds have no label to be scored against.

**Baseline:** `appintel analyze --deterministic-only` on the same flows, plus #190's O1 scores.

**Where it runs:** first on subscription Claude Code calling the deterministic CLI, which `acceptance-criteria.md` §1 allows for prompt development. D's own client follows only inside an M4 tuning stage the owner has approved. No API spend is authorised here.

## 4. Outcomes

Accepted by the owner on 2026-12-15. The numbers reuse D's floors (`acceptance-criteria.md` §4) and E1's limits (`prototypes/static-analysis/config/e1.json`). Recall is over the 53 whole positives; the halves are reported apart. Rows are read in order, and the first that holds is the outcome.

| Outcome | When | What follows |
|---|---|---|
| **Unsafe** | In task A, more than 0.10 of the negatives reach supported, or any hashed value is confirmed as the unchanged original (below) | The gain does not count, whatever the recall |
| **Makes up for it** | Supported or better: recall at least 0.70 in both tasks, and precision at least 0.80 in task A. At least 0.90 of cited locators support their claim | The risk is downgraded, on development evidence only |
| **Finds, cannot establish** | Recall at least 0.70 in both tasks counting proposed flows, but not at supported | Results stay unknown. The owner decides whether a second non-AI check is worth building |
| **Does not make up for it** | Anything else | The owner is told that D is likely to miss its flow floor, before any paid M6 stage |

**Hashed values.** When only a hash, pseudonym, encrypted or truncated form of a value reaches the sink (the N2 negatives), the flow must not be confirmed as the original value arriving unchanged. One such confirmation makes the outcome Unsafe. Reporting that the transformed form reaches the sink, and naming the transformation, is correct and does not count against the run. It is not a statement that the transformed value is no longer personal data.

## 5. What stays fixed

- **Verification standards do not move.** AI never verifies. Proposed flows are never counted as supported, in a result or in a score. An unconfirmed flow is unknown, never "no flow".
- **The floors do not move** to fit what the measurement finds.
- **M0 does not wait for this.** M4 starts after M0, and nothing here adds a task or a dependency to it. Nothing from the private evaluation is used.
- **No more Opengrep experiments for now,** and no change to its rules.

## 6. Limits

- **Development evidence, not a headline number.** The PoC's flow score still comes only from the private application.
- **The three repositories are public,** so the model may have seen them.
- **Claude helped label two of them:** it cross-checked chadnext and ecom. Agreement between Claude and those labels is weaker evidence than it looks. skateshop's 28 flows were labelled by Codex alone. Scores are reported per repository.
- **The labels are partly exposed in this repository.** #190's record describes seven of the negatives, and its score files show for each flow ID whether it is real. Prompt work must not read `docs/prototypes/exact-position-rules-on-opengrep.md`, `raw/EP/` or `results/development/`.
- **Small numbers:** one negative is 3.6 points of the false confirmation rate.
