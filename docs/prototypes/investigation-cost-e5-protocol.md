# E5: investigation cost calibration, pre-registered protocol

Status: draft, revision 2 after Codex's review (§13). Not run. Date: 2026-12-10. Ticket: "E5: investigation cost calibration on subscription" (#78), approved by decision 0014 (rule 7). Code, prompts and tests: `prototypes/investigation-cost/`. Reviewer: Codex, before T0 and after analysis (§10).

Marks: **[V]** verified (source named), **[VC]** vendor claim, **[A]** assumption, **[P]** proposal. Nothing here is a decision.

**Purpose.** A budget estimate, not a research project. E5 aims at decisions that hold within about ±30%, and prefers simple rules to correction machinery.

## 1. What it feeds

E5 produces a **recommendation** for "Budget, run plan and private-application size" (#84). The owner decides there. The recommendation covers:
- D's unit costs, replacing the $4 per application and $1.50 per scenario in `../evaluation/acceptance-criteria.md` §8;
- the private application's size (decision 0014);
- the effort level and per-type turn ceilings (decision 0004, rule 7).

The audit assessment (`../reviews/2026-12-10-audit-assessment.md` §5) recomputed $4 to $22 per application, about $9 in the mid case, and about $130 for stages 1 to 4 against $99 [A: arithmetic on assumed shapes]. Scope is decision 0014's: TypeScript (Next.js, Express, Prisma, Drizzle), five GDPR requirements (Reqs 3, 6, 9, 12, 13), macOS.

## 2. Hypotheses (falsifiable; the decision table does not depend on them)

| Id | Prediction |
|---|---|
| H1 | At high effort, the median D-bound cost of one core investigation is $0.30 to $0.80 |
| H2 | Medium costs at least 25% less than high and answers with evidence at most 10% fewer items |
| H3 | Median main-model requests per investigation ≤ 25; context at the last request ≤ 80k tokens |
| H4 | Cost grows sub-linearly with scope lines (doubling lines raises cost by less than 1.6×) |
| H5 | Task analysis costs ≤ $1 (the 0012 floor); a scenario costs ≤ $1.50 |
| H6 | Matched repeats differ by at most 30% of the lower run |
| H7 | The $4 per application assumption is too low at the mid counts of §8 |

## 3. Proxy and its biases

One subscription Claude Code headless run on Sonnet 5.5 stands for one D investigation. Each run gets:
- a fresh context and our system prompt in place of Claude Code's;
- only Read, Grep and Glob, with no shell, subagents or MCP;
- a frozen list of mandatory items with ids;
- a JSON schema that requires one disposition per id;
- a safety ceiling of 60 turns.

**A turn is one main-model request**: a distinct assistant message id with no parent tool-use id. The CLI's `num_turns` is recorded beside it and any difference is reported.

| Bias | Handling |
|---|---|
| Cache pattern: the subscription gets 1-hour writes and cross-run hits; D gets 5-minute writes | Report the **raw** proxy cost (observed counters at observed TTL rates), plus two D cases. **Warm:** the observed counters with every write at the 5-minute rate. **Cold:** the first request writes its whole prefix; each later request reads the previous context and writes only the new tokens; a context that shrinks is written again. **The fit uses max(cold, warm).** No per-request reattribution is attempted |
| Claude Code's tool definitions and harness text | T0 measures the fixed overhead and reports it as a diagnostic. It is **not** subtracted, which is conservative |
| D proposes each claim through a tool call; the proxy writes one final JSON | Net replacement, with the claim content already paid in output. **Low:** one extra request at the end, reading the last context, plus 50 tokens of acknowledgement per claim or question. **High:** one request per claim or question, each reading the last context, plus 100 tokens of acknowledgement and 150 output tokens of framing. The table reports whether K1 to K3 changes between low and high |
| Early exit: raw-code search may end in a question where D's model or engine tools would expose a lead | **Unmeasured.** Raw-code cost is therefore not an upper bound |
| Raw-code tools return whole ranges; D's model tools return compact facts | Not corrected (tends to overestimate) |
| Helper-model calls and harness calls on the same model | Helper models are reported apart. Per-request totals are reconciled against `modelUsage` once, and the gap is reported |
| Model parity between subscription and API; `--effort` maps to the API effort | Assumed, as in 0012 §2 [A] |

## 4. Repositories

Pins come from `static-analysis-e1-e2-protocol.md` (branch `exp/static-analysis-protocol`) [V, read 2026-12-10].

- **R1:** `digitalocean/sea-notes-saas-starter-kit` at `c9385c6c71fdb69303a5629d88213cbddd3b723b` (Prisma, about 23k lines, one deployable, E1/E2 tuning). It is the single-component case. `codu-code/codu` (tuning) is the spare if R1 cannot be used.
- **R2:** `body-emad1223/ecommerce-platform`, pinned at `e0611a5d924e410f0bba40422eeb4a4e22c89d29` (Next.js storefront plus an Express API, Prisma and BullMQ, 44k lines). E1/E2 holds this repository out.
  - **Why E5 may use it:** E5 produces no labels, rules or tuning.
  - **Isolation:** every R2 input and output (coverage lists, prompts, prior bundle, diff, traces) stays in `E5_HOME`, outside every worktree. Until E1/E2's held-out scoring is complete, the repository receives only hashes and aggregate numbers. No E1/E2 arm builder is given the path.
- **R2's snapshot** is the parent X of a frozen change X→Y (§5). It is not the pinned commit itself, unless the pinned commit is Y's parent.
- **Evaluation subjects are never measured by any tool.** saas-starter uses its recorded figure: about 3,600 lines [V as recorded, `../research/technical/benchmarks-and-ground-truth.md`]. The OTel demo is out (0014).
- **Line counting:** as in E1/E2, all `.ts`, `.tsx`, `.js` and `.jsx` lines, with dependency and build directories skipped.

## 5. Frozen inputs (`freeze.py`, before T0)

- **Snapshots** are `git archive` exports, with no `.git`, so a run cannot see later history.
- **Components** are directories at depth ≤ 2 whose `package.json` depends on `next` or `express`.
- **Scopes:**
  - ARCH takes R2's Express component, and the second scope (ARCH2) takes the Next.js one.
  - INV takes the component with the most models.
  - FLOW, GDPR, TASK and the optional types take the whole application.
  - R1 has one component.
- **Mandatory items** are generated deterministically from code patterns, given ids (`ARCH-001`…), and capped at 40 by even sampling (the total is recorded).
  - ARCH: the component's responsibility, files with entry points, and SDK integrations.
  - INV: Prisma models and Drizzle tables.
  - FLOW: files with external HTTP or third-party SDK calls.
  - GDPR: every model, asked against Req 9 (Art. 17 erasure). The four other requirements are priced from it (§8).
  - TASK: five fixed items.
- **Prior bundle, one per repository.** It holds the claims of that repository's first medium-effort ARCH, INV and FLOW runs. It is built once (`freeze.py prior`) and shared by both effort arms and by every dependent run (GDPR, TASK, BUSPROC, EXPLAIN). Runs read it from a per-run fixtures directory (`--add-dir`), never from another repository.
- **Change for change verification (R2).** The pair is the most recent first-parent, non-merge commit Y at or before the pin that touches at least two components and changes at most 400 lines, with X its parent. The direction is X→Y. Every R2 run reads snapshot X, so the prior bundle describes X only. If no commit qualifies, R2 uses the pin and the invalidation fraction falls back to the high-corner minimum (§8).
- **Tasks** are fixed in `prompts.md` (TASK_R1, TASK_R2).
- **Hashes.** Every input's SHA-256 goes into `E5_HOME/frozen/lock.json`. Only the hashes and pins are copied to `prototypes/investigation-cost/frozen.lock.json`.

## 6. Zero-spend gate and invocation

**Owner confirmation, before T0.** The owner writes `E5_HOME/owner-confirmation.json`, stating:
- that paid extra usage is **disabled** on the subscription, an account setting that only the owner can confirm;
- the approved `claude auth status` identity fields.

Without this file, nothing launches.

**Before every launch** (`billing_gate.py`; any inconclusive check refuses):
1. The owner confirmation is present and valid.
2. The environment has no `ANTHROPIC_*` or `CLAUDE_CODE_USE_*` variable, no `AWS_BEARER_TOKEN_BEDROCK`, `CLAUDE_CODE_OAUTH_TOKEN` or `CLAUDE_CONFIG_DIR`. This covers keys, tokens, base URLs, profiles, Bedrock, Vertex, Foundry and AWS.
3. No user or managed settings file sets `apiKeyHelper`, AWS credential helpers, a gateway, a non-claude.ai `forceLoginMethod`, or any of the variables in item 2 in its `env` block.
4. No Anthropic profile files exist.
5. `claude auth status --json` is a non-generating check. It must exit 0, report `authMethod` `claude.ai`, and match the approved identity fields. `authMethod` and its values `none`, `claude.ai`, `oauth_token`, `api_key`, `api_key_helper` and `third_party` are documented [V, CLI reference, 2026-12-10].

**Second line.** `run.py` reads the stream live. If the `init` event shows an API-key source, another model, or tools beyond Read, Grep, Glob, `StructuredOutput` and `EndConversation`, it terminates the run and stops E5. `--max-budget-usd 5` is only a runaway cap, not a zero-spend control.

**Invocation** (`run.py`, `build_argv`), flags checked against v2.1.332 `--help` and the CLI reference [V]:

```
claude -p <frozen prompt> --model claude-sonnet-5-5 --effort medium|high --max-turns 60
  --tools Read,Grep,Glob --allowedTools Read,Grep,Glob --disallowedTools "mcp__*"
  --permission-mode dontAsk --permission-prompts none
  --restricted --safe-mode --strict-mcp-config --disable-slash-commands
  --add-dir <run fixtures> --system-prompt-file <frozen> --json-schema <frozen>
  --output-format stream-json --verbose --no-session-persistence --max-budget-usd 5
```

- **Working directory:** the scope root of the exported snapshot. `--restricted` confines file tools to it and to `--add-dir`.
- **Outside the model's reach:** traces and metadata go to `E5_HOME/runs/<id>/`.
- **Wall time:** SIGINT after 20 minutes.
- **`--bare` is not used:** it ignores the subscription login.

**Recorded per run:**
- from `init`: version, model, tools, API-key source;
- per main-model request: input, cache-write (5-minute and 1-hour) and cache-read tokens;
- the tool calls, and the line ranges each Read or Grep returned;
- from `result`: subtype, `num_turns`, durations, `usage`, `modelUsage`, `total_cost_usd` (recorded, not used) and `structured_output`;
- compaction events.

Per-request output tokens are placeholders, so output comes from `result` [V, Claude Code cost-tracking docs].

## 7. Run matrix (`matrix.csv`: 26 required, 2 optional, at most 30)

| Phase | Runs | n |
|---|---|---|
| Pre-flight | **T0:** Read one file, with `--max-turns 1`. Built to hit the cap; also measures the fixed overhead and checks auth and tools. **T1:** read five files of known bytes, giving tokens per byte (diagnostic) | 2 |
| Core | {ARCH, INV, FLOW, GDPR} × {R1, R2} × {medium, high} | 16 |
| Matched repeats | ARCH and FLOW on R2, a second run at **both** efforts | 4 |
| Second scope | ARCH on R2's storefront, medium | 1 |
| Task analysis | TASK on R2 (2 runs) and on R1 (1 run), medium | 3 |
| Optional | BUSPROC and EXPLAIN on R2, medium | 2 |

- **No Opus.** No change-verification model run (§8).
- **Order is fixed and counterbalanced.** The matched pairs run medium, high, high, medium (ARCH) and high, medium, medium, high (FLOW). Other cells alternate which effort runs first.
- **Batching:** five batches of at most six runs, one at a time, at least 15 minutes apart.
- **Reruns:** a run lost to a rate limit is discarded (`--rerun` keeps the old directory) and rerun. Reruns use the two slots up to 30; when they are short, required runs come first in matrix order.

## 8. From traces to a budget (`analyze.py`)

**Prices** [V, `../research/technical/claude-api-capabilities-and-cost.md` §3.1], Sonnet 5.5, per MTok: input 2, 5-minute write 2.50, 1-hour write 4, read 0.10, output 10. Output includes thinking.

1. **Per run:** raw, warm, cold, and **d = max(cold, warm) + the proposal adjustment** (low or high).
2. **Unit cost per type and effort.** Group runs by (repository, scope).
   - A group's value is the mean of its repeats at the mid point and the higher repeat at the high corner.
   - Fit a least-squares line in scope lines: component lines for ARCH and INV, application lines for the rest. With one distinct size the line is a constant.
   - Predictions are clamped at the cheapest observed group. Predictions outside the observed range are flagged.
   - Censored runs enter as observed values (lower bounds), multiplied by 1.5 at the high corner.
3. **Size grid (frozen).** Cells are K ∈ {5, 4, 3} components × L ∈ {60k, 40k, 25k, 15k} lines. Components are equal: L/K lines each.

   | Type | Count per application, mid (high corner) | Scope size |
   |---|---|---|
   | ARCH | K | L/K |
   | INV | K − 1 | L/K |
   | FLOW | 4 (5) | L |
   | GDPR | 5: Req 9 measured; Reqs 3, 6, 12, 13 at 1.0× (1.5×) of it | L |
   | BUSPROC | 2 (3); GDPR's unit if not run | L |
   | BIZCTX, EXPLAIN | 1 and 2 (5); 0.5× (1.0×) the median core unit if not run | constant |
   | Follow-up | 2 (3), priced at the median (maximum) core unit | L |

   - saas-starter is K = 1 at 3,600 lines, with ARCH 1, INV 1, FLOW 2 (3), GDPR 5, BUSPROC 1 (2), BIZCTX 1, EXPLAIN 2 (5) and follow-up 2 (3). It is always flagged as extrapolated.
   - Every cell must also meet **design constraints that do not change its price:** at least two cross-component flows carrying personal data, at least three external integrations, and at least two business processes spanning at least two components.
   - Tokens per byte (T1) are reported for orientation only. The fit is in lines, so the conversion does not affect the decision.
4. **Change verification costs no model call to decide what changed.** The diff and the read sets decide [P, architecture §6].
   - A run of R2 at X is **invalidated** if its returned files intersect the diff's files, if one of its Grep patterns matches an added or removed line, or if one of its Glob patterns matches a changed path.
   - f is the invalidated fraction of R2's medium core runs.
   - Affected objectives per scenario: a = max(1, round(f·N)) at the mid point and max(3, ⌈1.5·f·N⌉) at the high corner, where N is the subject's investigation count.
   - **Scenario cost** = TASK + a × the mean core unit.
5. **Ledger** (one row per stage, subject and scenario; assignment from `../evaluation/method.md`: S1, S3 and S6 on saas-starter, the rest on the private application):

   | Row | Count |
   |---|---|
   | Development: D tuning cap | $12 |
   | Demonstration cap | $5 |
   | Stage 1: saas-starter profile 1 | 1 application analysis |
   | Stage 2: private application, and saas-starter profile 2 | 1 application analysis each |
   | Stage 2: S1, S3, S6 (saas-starter); S2, S4, S5, S7 (private) | 1 scenario each |
   | Stage 3 (private): two consistency runs and two full re-analyses (S2, S4) | 4 application analyses |
   | Stage 3 (private): rerun with caching on | ρ = 0.2 (0.3) of an application analysis |
   | C_api, shown separately (private) | 1.0× (1.5×) of D's application analysis, plus S2 and S7 |
   | Stage 4 latency comparison (C on API, S1 and S2) | **shown separately, outside B_api** |

   - **B_api** is the sum of every row except stage 4. A and C run on subscription; their list-price-equivalent cost is information only.
   - **Floors checked:** application analysis ≤ $8 for both subjects, and task analysis ≤ $1 for both subjects (0012 §4).

## 9. Decision table (ordered; the first matching row applies)

| # | Condition | Result |
|---|---|---|
| 1 | Any launch without a passing gate, or any `init` anomaly | **INVALID**: no recommendation |
| 2 | A core type lacks an uncensored medium run on either repository, or TASK lacks one | **INSUFFICIENT EVIDENCE**: report what is missing |
| 3 | Effort: high is chosen only if, summed over the core types and paired by repository (repeats averaged), it answers **with valid evidence** at least 20% more items and costs no more than 1.5× medium. If recomputing with only first runs, or only second runs, changes the choice, effort is **unresolved** and the grid is priced at high | Effort |
| 4 | At the chosen effort, walk the cut ladder: L0 no cuts → L1 drop S3 and S5 → L2 C_api reduced to its application analysis → L3 drop C_api. At each step, take the first cell in the order (more components first, then more lines) with B_api ≤ $84 and every floor met | **K1** at L0, **K2** at L1 to L3, **K3** if none: reduce the objective set (one GDPR investigation for all five requirements; EXPLAIN by template), then the owner's options in #84 |
| 5 | Evaluate row 4 at the mid point and at the high corner (every range at its expensive end, proposal high, censored ×1.5) | **The recommendation is the high-corner result.** It is labelled **stable** if the mid point and effort agree, otherwise **range-sensitive**, with the mid result shown. The report also states whether proposal low versus high changes the mid result |

Definitions:
- **Answered with valid evidence:** the item's disposition is `answered`, and at least one of its claims cites a range whose first and last lines a Read or Grep in that run returned.
- **Turn ceilings:** ⌈1.5 × the largest observed request count⌉ per type at the chosen effort. They are a safety ceiling only, with **zero assumed savings**.

## 10. Reviews, stopping and deadline

- **RC1, before T0.** Codex reviews:
  - this protocol;
  - the code in `prototypes/investigation-cost/`, with `python3 -m unittest discover -s prototypes/investigation-cost/tests` passing offline;
  - the frozen inputs: `freeze.py subjects` output and the lock.

  Fixes are recorded in §13.
- **RC2, after T0 and T1.** Confirm:
  - `init.tools` and the API-key source;
  - that the T0 cap ended the run (`error_max_turns`);
  - the fixed overhead;
  - the `StructuredOutput` tool name.

  If the cap was not enforced, the 20-minute and $5 guards remain, and this is recorded.
- **RC3, after analysis.** Codex reruns `analyze.py` on the raw traces and checks every reported number and conclusion against them.
- **Stop early.** The optional runs are skipped only if the effort, the cell and the cut step are all identical with the optional types at their predeclared mid and high values.
- **Stop and report** on any gate refusal that cannot be fixed by unsetting a variable, any init anomaly, or subscription limits reached twice.
- **Deadline:** two calendar days after T0. Whatever exists then goes through the decision table, so rows 2 or 5 may apply.

## 11. Threats to validity

- **Proxy distance.** The proxy is not D's loop or tools, and the early-exit bias is unmeasured. The target precision is about ±30%; the high corner is the hedge.
- **Composition.** Application cost is a sum of single investigations, and orchestration overhead is not measured.
- **Few points.**
  - Two repositories plus one second scope.
  - One GDPR requirement stands for five.
  - One change stands for seven scenarios.
  - The ranges in §8 are predeclared rather than estimated.
- **Familiarity.** Public repositories may be familiar to the model, unlike the private application.
- **Subscription conditions.** Wall time is distorted (reported, not used). The CLI version is pinned for the whole set.

## 12. Outputs and cost

```
prototypes/investigation-cost/      (committed)
  e5conf.py        frozen constants: prices, grid, counts, ranges, gate lists
  billing_gate.py  pre-launch gate and init check
  freeze.py        snapshots, change pair, items, prompts, schemas, prior bundles, lock
  run.py           one run: gate, paths, invocation, live init check, metadata
  trace.py         stream-json parser: turns, usage, returned ranges, dispositions
  cost.py          raw, warm, cold, proposal low/high
  analyze.py       fits, grid, ledger, decision table -> JSON (aggregates only)
  matrix.csv       28 runs in fixed order and batches
  prompts.md       prompt templates
  tests/           offline tests and synthetic stream-json fixtures
  frozen.lock.json hashes and pins only (written by freeze.py)
E5_HOME (default ~/appintel-e5, outside every worktree; never committed while E1/E2 holds R2 out)
  git/ subjects/ frozen/ runs/ owner-confirmation.json
docs/prototypes/investigation-cost-e5-results.md   after RC3
```

**Cost:** $0 of API credits. No Anthropic API call is made, including token counting. Usage is the owner's subscription only: at most 30 headless runs.

## 13. Amendments

**2026-12-10, revision 2, after Codex's pre-run review of revision 1** (verdict "not ready"):
- **Accepted:**
  - a zero-spend gate before every launch, with the owner's confirmation that extra usage is disabled;
  - reviewed code with offline tests before T0;
  - a frozen size grid with a total order;
  - turn caps reduced to ceilings with no savings;
  - censored runs treated as lower bounds;
  - same-repository prior bundles, with the change pair frozen parent-first;
  - frozen item ids and evidence checked against returned ranges;
  - a ledger by stage, subject and scenario, with both floors;
  - an ordered decision table including INSUFFICIENT EVIDENCE, and a deadline.
- **Simplified:**
  - cache handling is a cold/warm bound, with no per-request reattribution;
  - the overhead correction was dropped (T0 is diagnostic only);
  - the proposal adjustment is a low/high net replacement;
  - repeats are matched pairs on one repository and two types, rather than repeats of every cell;
  - the four unsampled requirements, follow-ups, ρ, C_api and the number of affected objectives take predeclared ranges, not measurements.
- **Changed:**
  - change verification is priced as deterministic invalidation plus the affected investigations; the model-run CHANGE triage is removed;
  - R2 is ecommerce-platform under the isolation rule in §4;
  - Opus runs were dropped (owner);
  - the budget counts API credit only (owner).
