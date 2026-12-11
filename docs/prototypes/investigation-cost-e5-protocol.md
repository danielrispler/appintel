# E5: investigation cost calibration, pre-registered protocol

Status: draft, revision 3 after Codex's protocol and code reviews (§13). See “Stopped” below for the run status. Date: 2026-12-10. Ticket: "E5: investigation cost calibration on subscription" (#78), approved by decision 0014 (rule 7). Code, prompts and tests: `prototypes/investigation-cost/`. Reviewer: Codex, before T0 and after analysis (§10).

Marks: **[V]** verified (source named), **[VC]** vendor claim, **[A]** assumption, **[P]** proposal. Nothing here is a decision.

*Amended 2026-12-11 (decision 0016, #174): the pointers to the closed #84 (§1 and row 5 of the §9 decision table) now point to #112, whose figures are set in `../evaluation/sizing-and-run-plan.md`.*

**Purpose.** A budget estimate, not a research project. E5 aims at decisions that hold within about ±30%, and prefers simple rules to correction machinery.

## 1. What it feeds

E5 produces a **recommendation** for "Budget, run plan and private-application size" (#112). The owner decides there. The recommendation covers:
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
- a safety ceiling of 60 main-model requests, counted live by the runner. The CLI's `--max-turns` is set to 150, because the CLI also counts tool calls (seen in preflight: 7 CLI turns for 2 requests).

**A turn is one main-model request**: a distinct assistant message id with no parent tool-use id. The CLI's `num_turns` is recorded beside it and any difference is reported.

**Every attempt is recorded from launch, with one state** (`trace.state`):

| State | Meaning | Fit | Evidence and effort |
|---|---|---|---|
| valid | Success, with exactly one well-formed disposition per frozen id | yes | yes |
| incomplete | Success, but the coverage is invalid | lower bound | no |
| censored | Stopped by the CLI turn or budget cap, or by our 60-request ceiling (the runner terminates; no STOP) | lower bound | no |
| preflight | T0 or T1 completed or hit its cap; not subject to the coverage check | no | no |
| partial | No result event (killed or timed out by the runner), or a result without the main model's `modelUsage` (flagged `usage_missing`); per-request counters only, output unknown | lower bound | no |
| rate_limit | An `api_retry` rate limit, or a `rate_limit_event` whose subscription window is rejected, without success | no; rerun | no |
| invalid | Any of the following, which takes precedence over everything else: init missing, malformed or wrong; any malformed line or runner exception; any overage seen at any point; an explicit execution error (any result subtype other than success, max turns or max budget), whatever else is present; a completed run with zero requests, with empty or zero main-model usage, or with no billing event | no; writes STOP | no |

- Lower bounds count at their observed value at the mid point and ×1.5 at the high corner.
- A discarded attempt (`batch.py --rerun RUN_ID REASON`) is kept for audit and excluded from fits, repeats and priors.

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

- **R1:** `digitalocean/sea-notes-saas-starter-kit` at `c9385c6c71fdb69303a5629d88213cbddd3b723b` (Prisma, 14,554 lines without tests, one deployable, E1/E2 tuning). It is the single-component case. `codu-code/codu` (tuning) is the spare if R1 cannot be used.
- **R2:** `body-emad1223/ecommerce-platform`, pinned at `e0611a5d924e410f0bba40422eeb4a4e22c89d29` (Next.js storefront plus an Express API, Prisma and BullMQ, 44k lines). E1/E2 holds this repository out.
  - **Why E5 may use it:** E5 produces no labels, rules or tuning.
  - **Isolation:** every R2 input and output (coverage lists, prompts, prior bundle, diff, traces) stays in `E5_HOME`, outside every worktree. Until E1/E2's held-out scoring is complete, the repository receives only hashes and aggregate numbers. No E1/E2 arm builder is given the path.
- **R2's snapshot** is the parent X of a frozen change X→Y (§5). It is not the pinned commit itself, unless the pinned commit is Y's parent.
- **Evaluation subjects are never measured by any tool.** saas-starter uses its recorded figure: about 3,600 lines [V as recorded, `../research/technical/benchmarks-and-ground-truth.md`]. The OTel demo is out (0014).
- **Line counting:** all `.ts`, `.tsx`, `.js` and `.jsx` lines, with dependency and build directories skipped.
  - **Test code is excluded** from items and line counts (`__tests__`, `test(s)`, `e2e` and similar directories, and `*.test.*` and `*.spec.*` files), because it is not part of the priced workload.
  - E1/E2 counts tests, so these figures are lower than E1/E2's.

## 5. Frozen inputs (`freeze.py`, before T0)

- **Snapshots** are `git archive` exports, with no `.git`, so a run cannot see later history.
  - **Credential-bearing files are removed** from every export: `.env*` except `.env.example`, `.env.sample` and `.env.template`, keys and certificates, `.npmrc`, `.netrc`, and credentials or service-account files.
  - `freeze.py` refuses if any remain.
  - At the current pins this removed two files from R2 and none from R1.
- **Components** are directories at depth ≤ 2 whose `package.json` depends on `next` or `express`.
- **Scopes:**
  - ARCH takes R2's Express component, and the second scope (ARCH2) takes the Next.js one.
  - INV takes the component with the most models.
  - FLOW, GDPR, TASK and the optional types take the whole application.
  - R1 has one component.
- **Mandatory items** are generated deterministically from code patterns, given ids (`ARCH-001`…), and capped at 40 by even sampling (the total is recorded).
  - ARCH: the component's responsibility, files with entry points, and SDK integrations. For Next.js components this adds pages, layouts and outbound HTTP client modules.
  - INV: Prisma models and Drizzle tables.
  - FLOW: files with **candidate** external calls (HTTP clients and instances, declarative API clients, SDK calls). The model confirms or rejects each one; they are not presumed sinks.
  - GDPR: every model, asked against Req 9 (Art. 17 erasure). The four other requirements are priced from it (§8).
  - EXPLAIN: a candidate finding to verify, not a stated conclusion.
  - TASK: five fixed items.
- **Prior bundle, one per repository** (`freeze.py prior`).
  - **Contents:** the claims of that repository's first medium-effort ARCH, INV and FLOW attempts, each of which must be in state valid. A claim is kept only if a locator cites lines that the source run's own tools returned; only those locators are kept.
  - **Paths:** locators are rebased to the application root.
  - **Provenance:** each claim records its source run, and the bundle records each source attempt and the snapshot.
  - **Use:** one bundle is shared by both effort arms and by every dependent run (GDPR, TASK, BUSPROC, EXPLAIN).
  - **Immutability:** it is fixed once any dependent run has launched.
  - **Checking:** before each dependent launch, `run.py` verifies the bundle's hash against the lock and checks that every source attempt recorded in it is still the live, valid attempt. Once a dependent has launched, a source run cannot be rerun. Runs read the bundle from their own fixtures directory, and **citations to it never count as code evidence**.
- **Change for change verification (R2).** The pair is the most recent first-parent, non-merge commit Y at or before the pin that touches at least two components and changes at most 400 lines, with X its parent. The direction is X→Y. Every R2 run reads snapshot X, so the prior bundle describes X only. If no commit qualifies, R2 uses the pin and the invalidation fraction falls back to the high-corner minimum (§8).
- **Tasks** are fixed in `prompts.md`. TASK_R2, an order-history export, was chosen to be unrelated to evaluation scenario S7.
- **Hashes.** Every input's SHA-256 goes into `E5_HOME/frozen/lock.json`, and `run.py` re-verifies them before each launch. Only the hashes and pins are copied to `prototypes/investigation-cost/frozen.lock.json`.

## 6. Zero-spend gate and invocation

**Owner confirmation, before T0.** The owner writes `E5_HOME/owner-confirmation.json`, stating:
- that paid extra usage is **disabled** on the subscription, an account setting that only the owner can confirm;
- the approved `claude auth status` identity: non-empty `email` and `orgId`.

Without this file, nothing launches.

**Before every launch** (`billing_gate.gate()`; any inconclusive check refuses):
1. No `E5_HOME/STOP` marker exists. An invalid attempt writes one, and it is removed only by hand after a review.
2. The owner confirmation is present and valid.
3. **The child environment is constructed, not inherited:** `PATH` (the `claude` binary's directory plus the system directories), `HOME`, `USER`, `LOGNAME`, `TMPDIR`, `TERM` and the locale variables, and nothing else from the parent. `USER`, `LOGNAME` and `TMPDIR` are needed for the keychain login: without them the CLI reports `loggedIn` false [V, checked 2026-12-10]. Any API-key, token, base-URL, provider or file-descriptor credential variable therefore cannot reach the CLI.
4. No settings file, managed fragment (`managed-settings.d/*.json`) or managed preference (`com.anthropic.claudecode` plist) sets:
   - `apiKeyHelper`, AWS credential helpers, a gateway or `policyHelper`;
   - a `forceLoginMethod` other than claude.ai;
   - an `env` entry starting `ANTHROPIC_`, `CLAUDE_CODE_`, `AWS_`, `GOOGLE_`, `VERTEX_` or `AZURE_`.

   Server-managed settings cannot be inspected offline; this is accepted for a personal subscription and noted under threats.
5. No Anthropic profile files exist.
6. `claude auth status --json` is a non-generating check, run with **the same executable, environment and working directory** as the generating run. It must:
   - exit 0;
   - show `loggedIn` = true, `authMethod` = `claude.ai` and `apiProvider` = `firstParty`;
   - show a non-empty `subscriptionType`;
   - show `email` and `orgId` equal to the approved values.

   A missing field refuses. These field names were checked against the real output on 2026-12-10 [V]. Auth status has **no `apiKeySource` field**; that is checked in the init event only (second line), where it must be `none`. That field and value remain [A] until RC2, and a missing field fails.

`gate()` returns the only object that `launch()` accepts. `run.run()` is the single generating entry point.

**Second line.** `run.py` parses every stream line as JSON. **E5 stops, the attempt is marked invalid and the STOP marker is written** when any of the following occurs:
- a complete `system/init` does not precede the first assistant, user or result event;
- a line is malformed;
- a second init conflicts with the first;
- init shows an API-key source other than `none`, a model ID other than exactly `claude-sonnet-5-5`, a `claude_code_version` other than the one recorded in the lock at freeze (2.1.332), or tools outside Read, Grep, Glob, `StructuredOutput` and `EndConversation`;
- any line is not a JSON object, or any exception occurs in the stream loop.

**Third line.** Every `rate_limit_event` in the stream must show `isUsingOverage` false and `overageStatus` `"rejected"`. A missing field, or any other value, terminates the run and writes STOP. This holds after our request ceiling too: on reaching 60 requests the runner admits no further response, terminates, and keeps reading to the end of the stream so that a trailing billing event is still checked. A completed run with no billing event is invalid. In preflight, both runs showed `isUsingOverage: false` and `overageStatus: "rejected"` [V].

Termination is bounded: SIGTERM, then a 10-second wait, then SIGKILL and reaping. `--max-budget-usd 5` is only a runaway cap, not a zero-spend control.

**Invocation** (`run.py`, `build_argv`), flags checked against v2.1.332 `--help` and the CLI reference [V]:

```
claude -p <frozen prompt> --model claude-sonnet-5-5 --effort medium|high --max-turns 150
  --tools Read,Grep,Glob --allowedTools Read,Grep,Glob --disallowedTools "mcp__*"
  --permission-mode dontAsk --permission-prompts none
  --restricted --safe-mode --strict-mcp-config --disable-slash-commands
  --add-dir <run fixtures> --system-prompt-file <frozen> --json-schema <frozen>
  --output-format stream-json --verbose --no-session-persistence --max-budget-usd 5
```

- **Working directory:** the scope root of the exported snapshot. `--restricted` confines file tools to it and to `--add-dir`.
- **Outside the model's reach:** traces and metadata go to `E5_HOME/runs/<id>/attempt-NN/`.
- **Wall time:** after 20 minutes, the same bounded termination. The attempt becomes partial, a lower bound.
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
- **One experiment home, one launcher.**
  - Everything uses the one `E5_HOME`.
  - A single exclusive lock (`E5_HOME/launch.lock`) is held for the whole of any launch, from the STOP check through the end of the process. The STOP check and the attempt-count claim happen under it, and a concurrent launcher is refused.
  - **Every measured run goes through `batch.py`**, which holds the lock for the whole batch. `run.py` refuses a measured run without the batch lock; it launches only T0 and T1 directly.
  - A rerun is a one-run batch: `batch.py --rerun RUN_ID REASON`.
- **Batching and usage-aware scheduling** (`batch.py BATCH`):
  - five batches of at most six runs, run one at a time, at least 15 minutes apart;
  - before each batch, the latest five-hour utilisation is read from the newest `rate_limit_event`. The batch starts only if it is **below 50%**; otherwise it waits for that window to reset, which is a pause, not a failure. With no reading at all, the batch does not start;
  - each run's utilisation is logged in `E5_HOME/schedule.log`;
  - a rate-limited attempt ends the batch.

  Preflight showed the window already at 60–62% before any measured run.
- **Reruns:** a rate-limited attempt is discarded with a reason and rerun as a one-run batch. Every attempt, including discarded ones, counts toward the **hard limit of 30 launches**, which `run.py` enforces. When slots run short, required runs come first in matrix order. **After two rate-limited attempts, E5 stops** (a STOP marker) and reports.
- **Measured runs wait for RC2.** Every run other than T0 and T1 refuses to launch until `E5_HOME/rc2-accepted.json` exists.

## 8. From traces to a budget (`analyze.py`)

**Prices** [V, `../research/technical/claude-api-capabilities-and-cost.md` §3.1], Sonnet 5.5, per MTok: input 2, 5-minute write 2.50, 1-hour write 4, read 0.10, output 10. Output includes thinking.

1. **Per run:** raw, warm, cold, and **d = max(cold, warm) + the proposal adjustment** (low or high).
2. **Unit cost per type and effort.** Group the usable attempts (§3) by (repository, scope).
   - A group's value is the mean of its repeats at the mid point and the higher repeat at the high corner.
   - Fit a least-squares line in scope lines: component lines for ARCH and INV, application lines for the rest. With one distinct size the line is a constant.
   - Predictions are clamped at the cheapest observed group.
   - **At the high corner, each prediction is max(mid prediction, high-corner prediction)** at that size.
   - Extrapolation outside the observed range is flagged on the grid cell that needed it.
   - Constant types that were not run (BIZCTX, EXPLAIN) take a fraction of the median core unit at a stated **reference size**: 15k component lines and 40k application lines.
   - **Pricing at high effort.** Types with high-effort runs use them. Types or groups with medium runs only (TASK, the second scope, the optional types) use their medium value × **one multiplier: the median high/medium cost ratio over the matched core cells**. A required fit that is missing, or a needed multiplier that is missing, gives INSUFFICIENT EVIDENCE.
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
   - **Identities are application-relative.** Every file a run read, or a Grep returned (including files-only results, with no extension filter), is rebased from the run's component to the application root.
   - A run of R2 at X is **invalidated** if:
     - one of those files is in the diff;
     - one of its Grep patterns, with its search root, glob and case option, matches an added or removed line in a changed file under that root;
     - one of its Glob patterns matches an added or deleted file under its root. Glob matching treats `**` as zero or more directories, so `**/name` also matches at the root; a pattern without a slash matches the file name at any depth.
   - **f** is the invalidated fraction of a fixed denominator: `ARCH-R2-M1`, `ARCH2-R2-M`, `INV-R2-M`, `FLOW-R2-M1` and `GDPR-R2-M`.
     - If one of these is missing or unusable, f is undefined and the fallback a = 3 applies, flagged.
     - If the lock records a change, a missing or mismatched diff is an **error**, not f = 0.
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
   | C_api, shown separately (private) | 1.0× (1.5×) of D's application analysis; S2 and S7 at D's scenario cost, with no multiplier |
   | Stage 4 latency comparison (C on API, S1 and S2) | **shown separately, outside B_api** |

   - **B_api** is the sum of every row except stage 4. A and C run on subscription; their list-price-equivalent cost is information only.
   - **Floors checked:** application analysis ≤ $8 for both subjects, and task analysis ≤ $1 for both subjects (0012 §4).
   - **Reported beside the ledger:** helper-model tokens and Claude Code's cost estimate for them; whether the 1-hour/5-minute split of cache writes was estimated (it is, whenever the per-request and `modelUsage` totals differ); and the audit of all attempts.

## 9. Decision table (ordered; the first matching row applies)

| # | Condition | Result |
|---|---|---|
| 1 | Any attempt is invalid (gate, init or execution), discarded ones included | **INVALID**: no recommendation |
| 2 | T0 or a validated T1 is missing (all five reads returned in the first request), or the RC2 acceptance record (`E5_HOME/rc2-accepted.json`) is absent | **PREFLIGHT NOT ACCEPTED** |
| 3 | On either repository, a core type lacks a **valid** medium attempt in its primary scope (a second-scope run never stands in for one), or TASK lacks a valid attempt; or a fit or multiplier needed for the chosen effort is missing | **INSUFFICIENT EVIDENCE**: report what is missing |
| 4 | Effort uses a **fixed pairing by repeat index**, over valid attempts in the primary scope. Pairing 1 uses every cell's first repeats. Pairing 2 uses the second repeats where the matrix plans them (ARCH and FLOW on R2), and the first repeats elsewhere. A pair whose run is missing or not valid is missing; nothing is substituted. High is chosen only if, summed over pairing 1's 8 cells, it answers **with valid evidence** at least 20% more items and costs no more than 1.5× medium. If either pairing has a missing pair, or the two pairings disagree, effort is **unresolved**. If high wins or effort is unresolved, the grid is priced at high (§8.2) | Effort |
| 5 | At the chosen effort, walk the cut ladder: L0 no cuts → L1 drop S3 and S5 → L2 C_api reduced to its application analysis → L3 drop C_api. At each step, take the first cell in the order (more components first, then more lines) with B_api ≤ $84 and every floor met | **K1** at L0, **K2** at L1 to L3, **K3** if none: reduce the objective set (one GDPR investigation for all five requirements; EXPLAIN by template), then the owner's options in #112 |
| 6 | Evaluate row 5 at the mid point and at the high corner (every range at its expensive end, proposal high, lower bounds ×1.5, each prediction at least its mid value) | **The recommendation is the high-corner result.** It is labelled **stable** if the mid point and effort agree, otherwise **range-sensitive**, with the mid result shown. The report also states whether proposal low versus high changes the mid result |

> **Superseded 2026-12-11 (#173): row 5's cut ladder.** The order L1 (S3 and S5) before L2 and L3 (C_api) no longer applies. The evaluation's cut order is that of `../evaluation/acceptance-criteria.md` §8, with C_api placed before it and cut first: see `../evaluation/sizing-and-run-plan.md` §6. The rest of the table is kept as written, for history.

Definitions:
- **Valid completion:** exactly one well-formed disposition per frozen id. Answered means at least one claim with a statement and a locator; a question needs its text. No unknown or duplicate ids are allowed.
- **Answered with valid evidence:** the item is answered, and at least one of its claims cites a range inside the snapshot scope whose first and last lines a Read or Grep in that run returned. The prior fixture never counts.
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

  - that init carries `apiKeySource` with the value `none`. The auth-status field names were already checked before T0, on 2026-12-10.

  T0 is reported as the **total initial context**: system prompt, tools, prompt and schema. T1 is valid only if its first request read exactly the five frozen paths, each in full: no offset or limit, and every line returned. The frozen line count n is `len(splitlines())`; a file that ends with a newline may show n + 1, because Read displays an empty last line. Its tokens per byte is published only then. If the cap was not enforced, the 20-minute and $5 guards remain, and this is recorded. Acceptance is written to `E5_HOME/rc2-accepted.json`; without it, the analysis gives no recommendation.
- **RC3, after analysis.** Codex reruns `analyze.py` on the raw traces and checks every reported number and conclusion against them.
- **Stop early.** The optional runs are skipped only if the effort, the cell and the cut step are all identical with the optional types at their predeclared mid and high values.
- **Stop and report** on any gate refusal that cannot be fixed by unsetting a variable, any init anomaly, or subscription limits reached twice.
- **Deadline:** two calendar days after T0. Whatever exists then goes through the decision table, so rows 3 or 6 may apply.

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
- **Server-managed settings** cannot be inspected offline. This is accepted for a personal subscription; init and auth status are the checks.

## 12. Outputs and cost

```
prototypes/investigation-cost/      (committed)
  e5conf.py        frozen constants: prices, grid, counts, ranges, gate lists
  billing_gate.py  pre-launch gate and init check
  freeze.py        snapshots, change pair, items, prompts, schemas, prior bundles, lock
  run.py           one run: gate, paths, invocation, live init check, metadata
  batch.py         one batch: gap and five-hour utilisation check, runs in order, schedule log
  trace.py         stream-json parser: turns, usage, returned ranges, dispositions
  cost.py          raw, warm, cold, proposal low/high
  analyze.py       fits, grid, ledger, decision table -> JSON (aggregates only)
  matrix.csv       28 runs in fixed order and batches
  prompts.md       prompt templates
  tests/           offline tests and synthetic stream-json fixtures
  frozen.lock.json hashes and pins only (written by freeze.py)
E5_HOME (default ~/appintel-e5, outside every worktree; never committed while E1/E2 holds R2 out)
  git/ subjects/ frozen/ runs/<id>/attempt-NN/ owner-confirmation.json rc2-accepted.json STOP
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

**2026-12-10, freeze fixes after Codex's review of the frozen inputs:**
- ARCH items for Next.js components now include pages, layouts and HTTP client modules (ARCH2 went from 2 items to 26 of 51).
- The external-call pattern was generalised (R2 FLOW: 6 files to 31).
- R2's snapshot staying 49 commits behind the pin was accepted.

**2026-12-10, revision 3, after Codex's code review** (verdict "not ready"):
- **Accepted, failing closed:**
  - the gate: a constructed environment, the full auth-status field set, managed fragments and plists, approved account and organisation identifiers, a single generating entry point, and a STOP marker;
  - strict init handling with bounded termination;
  - application-relative invalidation identities, with a fixed denominator and a missing diff treated as an error;
  - prior bundles that are validated, rebased, hash-verified and immutable;
  - coverage validity (one well-formed disposition per id) and citations confined to the snapshot;
  - attempt states, an audit trail and a 30-launch limit across attempts;
  - scrubbing of credential files, tests excluded from the workload, candidate wording for FLOW and EXPLAIN, and a TASK_R2 unrelated to S7;
  - preflight acceptance as a decision row.
- **Simplified:**
  - pricing at high uses one median high/medium multiplier for medium-only types;
  - the high corner takes max(mid, high) per prediction;
  - constant fallbacks use a stated reference size.
- **Effect on sizes:** excluding tests moved R1 from 22,001 to 14,554 lines.

**2026-12-10, closure of Codex's remaining items (2, 3, 4, 5, 7, 9 and 11):**
- every stream exception goes through termination and STOP;
- init must carry the exact model ID and the CLI version frozen in the lock;
- effort uses a fixed pairing by repeat index, with no substitution;
- Grep filename results are kept whatever their extension;
- prior sources are checked to be live before each dependent launch, and a source cannot be rerun after a dependent has launched;
- an explicit execution error is invalid, and two rate limits stop E5;
- a result without `modelUsage` is at most a flagged lower bound;
- T1 must read the five frozen files in full;
- measured runs wait for RC2.

**2026-12-10, after the preflight** (gate, T0 and T1 run on the subscription; no API spend):
- the T1 line-count convention is frozen as n or n + 1 for files ending with a newline; the existing T1 trace re-validates as valid, with no rerun;
- preflight runs get their own state;
- the CLI `--max-turns` is raised to 150, and our own ceiling of 60 main-model requests is enforced live;
- `rate_limit_event` becomes a third billing check that fails closed;
- batches are scheduled by usage: they start only below 50% five-hour utilisation and otherwise pause until the window resets.

**2026-12-10, after RC2** (Codex: the preflight passed; T1 needs no rerun):
- At the request ceiling, the runner admits no further response and keeps reading for billing events; overage writes STOP even for a censored run, and a completed run without a billing event is invalid.
- One `E5_HOME` and one global launch lock: STOP and the attempt count are checked under it, and concurrent launches are refused.
- Measured runs launch only through `batch.py`, which holds the lock for the whole batch; a rerun is a one-run batch, and a missing five-hour reading means no start.
- Classification: an explicit error is always invalid; empty or zero usage, or zero requests, is invalid; a rejected window event counts as a rate limit.
- A glob matcher where `**` spans zero or more directories.

**2026-12-10, RC2 re-check fixes:**
- a trace with no billing event is invalid whatever its ceiling state;
- STOP is re-checked under the lock immediately before Popen, after authentication, and a refusal there uses no launch slot;
- any overage writes STOP at once inside the runner, and every batch audits all attempts, interrupted ones included;
- the batch uses only the most recent attempt's five-hour reading, and pauses if that attempt has none;
- all four main-model token counters must be present;
- a leading `/` in a Grep or Glob pattern anchors it to the search root.

**2026-12-10, RC2 closure** (Codex rc2c; items 3 and 5 closed):
- Termination begins when the 60th request is admitted.
- The four token counters are validated before any ceiling or censored classification; a missing counter is invalid and writes STOP.
- `batch.py` builds a repository's prior bundle (`freeze.build_prior`, no model) before its first dependent run, and refuses unless the source attempts are valid.
- **Accepted residual risk (rc2c item 2).** STOP can still be written in the instant between the last pre-launch check and the process start, for example while `stderr.txt` opens. Every writer of STOP holds the launch lock: the runner, and `batch.py` under the batch lock. No concurrent writer can therefore exist during a launch, and the window would require a writer outside E5. Accepted by the architect under the owner's delegation.

## Stopped (2026-12-10, decision 0015)

[Decision 0015](../decisions/0015-provisional-stack-and-build-first.md) stopped E5 after 16 valid runs of 30 planned. The protocol reports insufficient evidence because repository-2 medium GDPR and TASK runs were missing. No R2 or R3 review was done.

The [preliminary results](../../prototypes/investigation-cost/results/preliminary-2026-12-10.json) estimate $0.22–1.18 per bounded D investigation, with median low and high estimates of $0.38 and $0.85. Runs lasted 46–138 s and 333 of 341 answers carried evidence.
