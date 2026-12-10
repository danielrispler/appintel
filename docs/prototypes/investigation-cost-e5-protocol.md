# E5: investigation cost calibration, pre-registered protocol

Status: draft (not reviewed, not run). Date: 2026-12-10. Ticket: "E5: investigation cost calibration on subscription" (#78), approved by decision 0014 (rule 7). Prompts and schemas: `prototypes/investigation-cost/prompts.md` (part of this pre-registration). Reviewer: Codex (a different model family), before any run and after analysis (§10).

Marks: **[V]** verified (source named), **[VC]** vendor claim, **[A]** assumption, **[P]** proposal. Nothing here is a decision.

## 1. Decision it feeds

E5 produces a **recommendation** for "Budget, run plan and private-application size" (#84). The final run plan and the application's size are decided there with the owner, not here. The recommendation covers:

- **Unit costs in the staged run plan** (decision 0012, `../evaluation/acceptance-criteria.md` §8, and its amendment by 0014). The plan assumes about $4 per D application analysis and $1.50 per scenario, with no recorded derivation [V, §8]. The audit assessment (`../reviews/2026-12-10-audit-assessment.md` §5) recomputed $4 to $22 per application on Sonnet 5.5, about $9 in the mid case (about 25 turns, context 12k→80k, 1.2k output per turn, 12 to 20 investigations), and about $130 for stages 1 to 4 against $99 [A: arithmetic on assumed shapes, nothing measured].
- **The size target of the private evaluation application.** Decision 0014 makes it the primary subject and sets its size from E5: large and connected enough that incremental reuse and cross-component reasoning matter, within $99.
- **Per-objective budgets** (decision 0004, rule 7): turn caps and the effort level.

The revised scope comes from decision 0014: TypeScript only (Next.js, Express, Prisma, Drizzle), five GDPR requirements, macOS. E5 measures only cost shape (turns, tokens, context growth). It is not a quality experiment.

## 2. Hypotheses (predictions, fixed before running)

The decision criteria in §9 do not depend on whether these hold; they are recorded so the results can falsify them.

| Id | Prediction |
|---|---|
| H1 | Sonnet 5.5 at high effort: the median corrected cost of one core investigation is $0.30 to $0.80 |
| H2 | Medium effort costs at least 25% less than high, with less than 10% loss of mandatory items covered |
| H3 | Median natural turns per investigation ≤ 25, and context at the last step ≤ 80k tokens |
| H4 | Cost grows sub-linearly with scope size: doubling the scope's tokens raises cost by less than 1.6× |
| H5 | Task analysis plus change verification per scenario ≤ $1.50 at medium effort (the 0012 assumption) |
| H6 | The two runs of a repeated cell differ in cost by at most ±30% |
| H7 | The $4 per application assumption is too low for the revised scope at the mid count of investigations |

## 3. Proxy design and its biases

**Proxy.** One subscription-authenticated Claude Code headless run stands for one D investigation. It gets a fresh context, our own system prompt in place of Claude Code's (`--system-prompt-file`), only `Read`, `Grep` and `Glob`, no subagents, no shell, no MCP, a structured output schema, and a turn cap. The prompt carries the objective and a **mandatory coverage list** produced by a deterministic local script (`coverage/*.sh`, `rg` over the scope), because in D the engine supplies the coverage list from discovery (decision 0004, rule 2). Decision 0012 §1 permits subscription Claude Code for prompt experiments [V].

| Bias | Direction | Correction |
|---|---|---|
| Claude Code's tool definitions and harness text differ from D's tool schemas | Over | Measure fixed overhead F_CC with a trivial run (T0). Subtract ΔF = F_CC − (our system prompt + τ_D) from each run, where τ_D, D's tool schemas, is assumed 2,000 tokens [A], sensitivity 1k to 4k |
| Raw-code tools return whole file ranges; D's model tools return compact extracted facts | Over | Partly offset by the coverage list in the prompt. Otherwise not corrected; reported as an upper bound |
| D records each claim through a proposal tool; the proxy writes one final JSON | Under | Add E = ⌈claims / b⌉ extra steps per run, b = 5 claims per call [A], each costing the final context as cache read plus 300 output tokens [A]. Reported as "D-adjusted" beside "corrected" |
| D's prompts carry claim-type definitions, requirement text and untrusted-data wrappers | Under | Our system prompt includes a compact claim schema; D's real prompt size is measured at M4 and the formula re-run |
| Claude Code may add system reminders, a structured-output tool turn, or helper-model calls | Over | `--safe-mode`, `--restricted`, `--disable-slash-commands`; helper models appear in `modelUsage` and are reported apart from the main model, not counted as D cost |
| Subscription traffic gets a 1-hour cache TTL on the main conversation [V, Claude Code cost-tracking docs]; D uses 5 minutes | Neither on tokens | All cache writes are priced at the 5-minute rate. Within one run, steps are seconds apart, so the TTL does not change hit ratios |
| Cross-run cache hits on the shared prefix (system prompt plus tools) | Under, slightly | Reported as observed. D's investigations within one application analysis also share that prefix [A] |
| The model behind the subscription equals the API model | None assumed | Recorded, not tested (as in 0012 §2) |
| No whole-application run; per-application cost is composed from per-type costs | Either | Stated as a threat (§11) |

## 4. Repositories (parameter) and size measurement

- **R1, single application:** a Next.js app with Prisma or Drizzle, about 5k to 30k TypeScript lines, one deployable.
- **R2, multi-component:** at least two deployables (for example an Express API and a Next.js front end, or an `apps/*` monorepo), Prisma or Drizzle, about 30k to 150k TypeScript lines.
- **Source:** the development corpus chosen by the sibling protocol `docs/prototypes/static-analysis-e1-e2-protocol.md`, once it exists: the first repository in its list meeting each description, at its pinned commit. Decision 0014 makes that corpus the development set. Never saas-starter, the OTel demo, or anything in `appintel-evaluation`. **Fallback:** juice-shop (development set) as R1 only. It is Angular, Express and Sequelize, outside the revised stack, so a fallback run is labelled and the size fit then rests on sub-scopes of one repository.
- **Scopes** (what one investigation covers) are chosen per run by fixed rules in `matrix.csv`: ARCH and INV take one component (R1: the app; R2: the largest backend component and, for INV, the component holding the ORM schema). FLOW takes one sink class (external HTTP and third-party SDKs). GDPR takes Req 9, Art. 17 erasure.
- **Size of E5's repositories:** `scc` 4.1.0 (as in `../research/technical/real-repository-scale-measurements.md`) per repository and per scope. It reports files, code lines and bytes for TS, TSX, JS and Prisma or SQL, excluding `node_modules`, build output, generated clients and lock files; tests are reported separately. Tokens = bytes × k, with k taken from calibration run T1. The prior is about 0.4 tokens per character [VC, pricing page via `../research/technical/claude-api-capabilities-and-cost.md` §3.1].
- **Evaluation subjects are never measured by any tool.** saas-starter uses its recorded figure: about 3,600 lines of `.ts`/`.tsx` and five tables [V as recorded, `../research/technical/benchmarks-and-ground-truth.md`]. The private application's size is the free variable of §8.

## 5. Objectives to run

Prompt text, the shared system prompt and the output schemas are in `prototypes/investigation-cost/prompts.md`.

| Code | Workflow or objective (revised scope) | Scope | Mandatory coverage given in the prompt |
|---|---|---|---|
| ARCH | Architecture understanding | one component | its entry points, routes, outbound clients, package boundaries |
| INV | Data inventory | one component | its Prisma models or Drizzle tables and API payload types |
| FLOW | Flow confirmation per sink class | one sink class | the sink call sites that `rg` found |
| GDPR | GDPR coverage of Req 9, Art. 17 erasure | the application | the entities and flows named in the prior claims file, plus the requirement's text |
| BUSPROC | Business-process understanding | the application | routes grouped by top-level path |
| BIZCTX | Business-context extraction | README and docs only | the doc files |
| EXPLAIN | Explain finding | one synthetic finding | the finding and its cited locators |
| TASK | Task analysis | the application plus a prior claims file | the task text (an R2-specific feature request touching personal data) |
| CHANGE | Change verification (triage step) | a real diff from R2's history plus the prior claims file | the changed files |

The **prior claims file** is assembled from the structured outputs of the ARCH, INV and FLOW runs on R2 at medium effort. It stands in for D's warm knowledge model. GDPR, TASK and CHANGE run after it exists.

## 6. Exact invocation and recorded fields

Flags were checked against `claude --help` (v2.1.332) and the CLI reference at https://code.claude.com/docs/en/cli-reference, fetched 2026-12-10 [V]. `--max-turns` is documented there but absent from `--help`, so pre-flight T0 confirms that it is accepted [V doc, unverified locally]. `--bare` is **not** used: it reads only `ANTHROPIC_API_KEY`, never the subscription login [V, headless docs].

```bash
cd "$SCOPE_ROOT" && env -u ANTHROPIC_API_KEY -u ANTHROPIC_AUTH_TOKEN \
claude -p "$(cat runs/$ID/user.md)" \
  --model claude-sonnet-5-5 --effort "$EFFORT" --max-turns 60 \
  --tools "Read,Grep,Glob" --allowedTools "Read,Grep,Glob" --disallowedTools "mcp__*" \
  --permission-mode dontAsk --permission-prompts none \
  --restricted --safe-mode --strict-mcp-config --disable-slash-commands \
  --system-prompt-file "$P/prompts/system.md" \
  --json-schema "$(cat "$P/schemas/$TYPE.json")" \
  --output-format stream-json --verbose --no-session-persistence \
  --max-budget-usd 5 > "$P/raw/$ID.jsonl" 2> "$P/raw/$ID.stderr"
```

- The model is pinned by full ID; there are no Opus runs. `$EFFORT` is `medium` or `high`. `--max-turns 60` is a safety cap, not the measured cap: natural turn counts are the measurement. `--max-budget-usd` is a runaway guard on Claude Code's own estimate.
- **No API spend.** Both API-key variables are unset. Pre-flight checks that the `system/init` event reports no API key source; if it reports one, stop.
- **Repositories are untrusted.** `--restricted` and `--safe-mode` keep the repository's `.claude/` settings, hooks and `.mcp.json` from loading [V, CLI reference]; the run has no write or shell tool.
- **Recorded per run:**
  - From `system/init`: `claude_code_version`, `model`, `tools`, the API key source, `mcp_servers`.
  - From each main-loop assistant message, deduplicated by `message.id`: `input_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`, which give the context size per step, plus the tool calls and their paths. Per-step `output_tokens` is a placeholder and is not used [V, cost-tracking docs].
  - From the `result` event: `subtype`, `stop_reason`, `num_turns`, `duration_ms`, `duration_api_ms`, `usage`, `modelUsage` (per model: `inputTokens`, `outputTokens`, `cacheReadInputTokens`, `cacheCreationInputTokens`, `costUSD`), `total_cost_usd` (recorded, not used), `permission_denials`, `structured_output`.
  - Any `compact_boundary` event.
  - Metadata: repository, commit, scope, scope size, SHA-256 of the prompt and schema, start time, and whether the run was discarded for a rate limit.
- **Output tokens include thinking** [V, API usage reference, in the cost research doc §3.1]. The thinking share is estimated as total output minus visible text and tool-input tokens (bytes × k) [A, rough].

## 7. Run matrix (27 planned, 30 at most)

| Phase | Runs | Count |
|---|---|---|
| 0 Pre-flight | T0: trivial prompt ("Return `{}`"), Sonnet, medium, same flags (fixed overhead, tool list, auth). T1: read five named files of known bytes and return their line counts (tokens per byte) | 2 |
| 1 Core | {ARCH, INV, FLOW, GDPR} × {R1, R2} × {medium, high}, Sonnet, one run each | 16 |
| 2 Spread | Second run of {ARCH, INV, FLOW, GDPR} on R2 at medium | 4 |
| 3 Workflows | TASK and CHANGE on R2, Sonnet, medium | 2 |
| | **Required total** | **24** |
| 4 Optional | BUSPROC, BIZCTX, EXPLAIN on R2 at medium | 3 |

All runs use Sonnet 5.5; the owner dropped the Opus subset. Spread: batches of at most six runs, at least 15 minutes apart, one run at a time (no parallel runs). A run interrupted by a rate limit is discarded, recorded and rerun later; reruns use the 3 runs between 27 and the hard cap of 30.

## 8. Formulas

Prices per MTok [V, repo doc dated 2026-12-08]: Sonnet 5.5: input 2, 5-minute cache write 2.50, cache read 0.10, output 10.

1. **Run cost (equivalent list price),** for the main model's `modelUsage`: c = (I·p_in + W·p_w + R·p_r + O·p_out) / 10⁶. Helper models are reported in a separate column.
2. **Overhead correction:** c_corr = c − ΔF·(p_w + (T−1)·p_r) / 10⁶, where T is the number of main-loop steps.
3. **Proposal-tool adjustment:** c_D = c_corr + E·(X_T·p_r + 300·p_out) / 10⁶, where X_T is the context at the last step and E = ⌈n_claims / 5⌉.
4. **Per-type unit cost:** ĉ_t(e, S) = a_t + b·S. Fitted by least squares on c_D over the core runs at effort e, with a per-type intercept and a common slope b in scope tokens S. With 8 points per effort level this is a rough fit, and the medians and ranges are reported beside it. Types not run (optional skipped) take the median of the four core types [A].
5. **Investigations per application** [A, from the objective table in `../architecture/overview.md` §3 and `../product/poc-scope.md`]. For a private application of K components:

   | Type | Count | Low | Mid | High (K = 4) |
   |---|---|---|---|---|
   | ARCH | K | 4 | 4 | 4 |
   | INV | components with schema or payload types, K_d ≤ K | 2 | 3 | 4 |
   | FLOW | sink classes present, ≤ 5 | 3 | 4 | 5 |
   | GDPR | one per requirement in the revised slice | 5 | 5 | 5 |
   | BUSPROC, BIZCTX | 1 to 2, 1 | 2 | 2 | 3 |
   | EXPLAIN | violated or needs-review findings | 0 | 2 | 5 |
   | Follow-up (resolve open question; one round) | | 0 | 2 | 3 |
   | **N** | | **16** | **22** | **29** |

   This is above the 12 to 20 in the earlier recomputation, because the revised scope has one GDPR investigation per requirement (Reqs 3, 6, 9, 12 and 13) and per-component architecture. For saas-starter (one component, about 3,600 lines, recorded), the mid count is 15 [A]: ARCH 1, INV 1, FLOW 2 (Stripe, datastore), GDPR 5, BUSPROC and BIZCTX 2, EXPLAIN 2, follow-up 2.

   C_app(K, S) = Σ_t n_t · ĉ_t(e, S_t).
6. **Scenario cost:** c_scen = ĉ_TASK + ĉ_CHANGE + a·ĉ_avg, where a = affected objectives re-run per change, 1 to 3, mid 2 [A, decision 0004 re-runs affected objectives only].
7. **API-credit total.** It counts only spend that draws on the $99. A and C run on subscription; their equivalent list-price cost is reported for information only and never enters B_api. The reserve is kept separate. Run counts follow 0012 §8 with the OTel demo removed (decision 0014); the final counts are set in #84.

   B_api = 12 (D tuning cap) + 5 (demonstration cap) + D + C_api

   - D = 2·C_app(saas-starter) [profiles 1 and 2] + n_P·C_app(P) + ρ·C_app(P) + 7·c_scen(P). Here n_P = 5: one in stage 2, two consistency runs and two full re-analyses for S2 and S4 in stage 3. The private application keeps its three runs (0014).
   - C_api = C_app(P) + 2·c_scen(P) for S2 and S7. Per the owner, C_api is estimated as D's application analysis without the knowledge-model stages; those stages are deterministic, so the model cost is taken as equal [A].
   - ρ is the uncached fraction of the rerun with caching on: 0.1 to 0.3 [A].
   - The stage 4 latency comparison is not counted: under this rule only D, D tuning, C_api and the demonstration spend credits. Whether it survives is for #84.
8. **Size target.** Evaluate B_api on a grid: K ∈ {3, 4, 5}, total TypeScript code lines ∈ {10k, 20k, 40k, 60k}, at medium effort, mid counts. The recommended target is the largest cell with K ≥ 3 that satisfies the criteria in §9.

## 9. Decision criteria (fixed in advance)

All of these use corrected, D-adjusted, medium-effort figures at mid counts, unless stated. **Their outcome is a recommendation to #84**, where the owner decides the run plan and the size.

| Id | Condition | Recommendation |
|---|---|---|
| K1 Fit | A cell with K ≥ 3 has B_api ≤ $84 ($99 less the plan's $15 reserve) **and** C_app(P) ≤ $8 (D's own cost floor, 0012 §4) **and** B_api ≤ $94 when per-type maxima replace the fitted values | Size the private application at the largest such cell. Replace §8's $4 and $1.50 with the measured unit costs |
| K2 Shrink | No cell fits K1, but one does after, in order: (a) turn caps per the turn rule below, (b) dropping S3 and S5 (the only API-saving item left in 0012's cut order once the OTel demo is gone and C's runs are on subscription), (c) reducing C_api to its application analysis, then dropping it (it is subject to budget approval, 0014) | Recommend the smallest set of cuts that fits, and name the stages that shrink. 0012's never-cut list and the private application's three runs stay intact |
| K3 Escalate | Nothing fits after K2, or C_app at K = 3 and 10k lines exceeds $8 | Before any paid pilot: reduce the objective set (one GDPR investigation for all five requirements; EXPLAIN by template, without the model) and recompute. If it still fails, #84 chooses between more credits, a smaller private application, fewer private-application runs, or revising the $8 floor |

**Effort.** Medium is recommended unless high covers at least 20% more mandatory items, or cites at least 10 points fewer invalid locators (checked deterministically: the file exists and the line is in range), in at least 2 of the 4 core types, **and** high costs no more than 1.5× medium.

**Turn caps.** Per type, cap = max(⌈1.25 × the largest natural step count at the chosen effort⌉, the step at which the last mandatory item was first read). A type whose natural step count exceeds 40 is flagged for splitting into narrower objectives.

**Spread.** If a repeated pair differs by more than 50%, the size fit uses the higher run of each pair.

**Proxy weight.** If ΔF or the proposal adjustment changes a type's cost by more than 30%, the budget fit uses the higher of the corrected and the uncorrected value.

## 10. Review checkpoints, stopping and time-box

- **RC1, before any run.** Codex (a different model family) reviews this protocol, the prompts and the schemas. Checks: criteria fixed, prompts objective-shaped and not leading, the tool set read-only, no API path, run count. Changes are recorded in a dated amendment section before execution.
- **RC2, after pre-flight.** Confirm that `init.tools` holds only Read, Grep, Glob and Claude Code's mandatory extras (for example `EndConversation` and a structured-output tool), that no API key is used, that `--max-turns` is honoured, and that ΔF is plausible. A flag fix is recorded as an amendment; then the core phase runs.
- **RC3, after analysis.** Codex recomputes every table from `raw/*.jsonl` with `analysis/cost.py` and checks each conclusion in the results document against the raw rows.
- **Stop when evidence suffices.** After phases 1 to 3, if the K1, K2 or K3 outcome is the same when every type takes its minimum and when it takes its maximum observed cost, skip phase 4.
- **Stop and report.** If a tool other than the allowed set cannot be removed; if the init event shows API-key authentication; or if subscription usage limits are reached twice (pause, then finish on a later day or stop with what exists).
- **Time-box.** One working day of active effort, including analysis. At most 30 runs. A run longer than 20 minutes of wall time is ended with SIGINT and recorded as interrupted.

## 11. Threats to validity

- **Proxy distance.** The proxy does not use D's tools or loop (§3). The results bound D's cost; they do not predict it to better than about ±50% [A].
- **Composition.** Per-application cost is summed from single investigations. Orchestration, retries, follow-up rounds and schema-compile latency are not measured.
- **Small n.** About 22 cost points on two repositories, so the size slope is weak. The fit is reported with its points, not as a law.
- **Repository representativeness.** Public starters are simpler than the private application by design. A fallback to juice-shop is outside the revised stack.
- **Subscription conditions.** Throttling distorts wall time (reported but flagged, as in 0012). Model parity is assumed. The Claude Code version is pinned for the whole run set.
- **Effort.** We assume Claude Code's `--effort` maps one to one to the API `effort` [A].
- **Not a quality result.** The coverage and locator checks are only a guard for the effort choice.

## 12. Outputs and cost

```
prototypes/investigation-cost/
  prompts.md            pre-registered prompts and schemas (source for prompts/ and schemas/)
  prompts/ schemas/     files generated from prompts.md, hashed
  coverage/             rg scripts that build mandatory coverage lists per scope
  matrix.csv            run id, phase, type, repository, commit, scope, model, effort
  run.sh                the invocation in §6, one run per call
  raw/                  <id>.jsonl, <id>.stderr, <id>.meta.json
  analysis/cost.py      formulas in §8, price table, reads raw/
  analysis/results.csv  one row per run
docs/prototypes/investigation-cost-e5-results.md   results, criteria outcomes, amendments (after RC3)
```

**Cost:** $0 of API credits. No Anthropic API call is made, including the free token-counting endpoint. Usage is the owner's Claude Code subscription only: at most 30 headless runs, spread over the time-box. Raw transcripts contain code from public repositories only.
