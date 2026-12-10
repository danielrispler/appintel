# Claude API capabilities and cost model for the reasoning layer

Status: draft
Date: 2026-12-08
Ticket: https://github.com/danielrispler/appintel/issues/13
Method: desk research on official Anthropic documentation and public repository metadata. No API call was made and no money was spent. No code from any examined repository was built or run.

Marking: **[V]** verified against the cited URL on 2026-12-08. **[VC]** vendor claim (Anthropic's own statement, not independently measured). **[A]** assumption of this document. **[P]** proposal.

## 1. Question

Which Claude API features should the reasoning layer rely on, how can a Rust core call them, and what does a full analysis of one mid-size repository plausibly cost per model under a few orchestration shapes?

## Short answer

- **Features to rely on [P, each part [V] below]:** the plain Messages API with client-defined tools and a hand-written tool loop, structured outputs (`output_config.format`) and `strict: true` tools for every machine-read result, prompt caching with explicit breakpoints, `usage` fields for cost accounting, and the Message Batches API for non-interactive stages. Treat compaction, context editing, task budgets and Managed Agents as optional later work.
- **Calling from Rust:** there is no official Anthropic SDK for Rust. The official SDKs cover Python, TypeScript, C#, Go, Java, PHP and Ruby. The community Rust crates I inspected are stale or incomplete (the most-downloaded one has no prompt-cache fields, no structured outputs and only the removed `budget_tokens` thinking form). Use plain HTTP (`reqwest` plus our own serde types) behind a small trait. The Agent SDK is Python and TypeScript only; from Rust it means running the Claude Code CLI as a subprocess.
- **Cost of one mid-size repository (assumed 400K tokens), default assumptions, standard pricing [A]:**

  | Model | Claude alone (A) | Claude with tools (B) | Staged pipeline (C) |
  |---|---|---|---|
  | Claude Fable 5.2 | $18.09 | $8.82 | $8.65 |
  | Claude Opus 5.5 | $9.73 | $4.88 | $4.35 |
  | Claude Sonnet 5.5 | $4.86 | $2.44 | $2.17 |
  | Claude Haiku 5.5 | $1.39 | $0.44 | $0.11 |

  Batch halves A and C. These figures swing by a factor of 2 to 7 with the cache hit ratio and the number of agent turns (section 4.6), so treat them as a model to re-run, not as a forecast.

  **Correction (2026-12-10, decision 0014):** the planning later used a unit cost of about $4 per application analysis (`../../evaluation/acceptance-criteria.md` §8). Neither this model nor any other document records how that figure was derived.
  - **Recomputed:** the review recomputed it with live pricing at $4 to $22 on Sonnet, with a mid case of about $9 (`../../reviews/2026-12-10-audit-assessment.md` §5).
  - **Re-estimated by:** "E5: investigation cost calibration on subscription" (#78).
  - **Batch:** it does not apply to AppIntel's investigations, which are tool loops like scenario B (decision 0004, amended).
- **$100 budget [A]:** about 20 to 23 runs on Opus 5.5 and about 41 to 46 on Sonnet 5.5 for the three scenarios. A plan of 4 configurations x 3 repositories x 3 repeats (36 runs) costs about $214 on Opus 5.5 and about $107 on Sonnet 5.5, so it does not fit unless a cheaper model, batch, or fewer repeats is used (section 4.7).
- **Contradiction with the brief's implicit assumptions:** `temperature`, `top_p` and `top_k` are removed in API version 2026-10-21, so repeatability cannot be tuned with sampling settings, and no `seed` parameter exists in the Messages request reference [V].

## 2. Alternatives considered

| Area | Alternatives | Choice [P] |
|---|---|---|
| Orchestration surface | Messages API with own loop; SDK tool runner; Claude Agent SDK; Managed Agents | Messages API, own loop (matches "no premature platform" in `AGENTS.md`) |
| Rust access | Official SDK (does not exist); community crates; raw HTTP; Agent SDK via CLI subprocess; Python or TypeScript sidecar | Raw HTTP behind a trait |
| Structured result | Free text plus parsing; forced tool call; `output_config.format`; strict tools | `output_config.format` for final answers, `strict: true` for tool inputs |
| Cost control | Single big context; agent loop; staged pipeline over extracted facts | Staged pipeline (scenario C) as the primary design, scenarios A and B as baselines |
| Test determinism | Rely on model repeatability; record and replay at the HTTP layer | Record and replay |

## 3. Findings by feature

### 3.1 Current models and prices [V]

Source: https://platform.claude.com/docs/en/about-claude/pricing and https://platform.claude.com/docs/en/models/overview (both fetched 2026-12-08). Prices in USD per million tokens (MTok).

| Model (API id) | Input | 5m cache write | 1h cache write | Cache read | Output | Batch in/out |
|---|---|---|---|---|---|---|
| Claude Fable 5.2 (`claude-fable-5-2`) | 8 | 10 | 16 | 0.20 | 40 | 4 / 20 |
| Claude Opus 5.5 (`claude-opus-5-5`) | 4 | 5 | 8 | 0.20 | 20 | 2 / 10 |
| Claude Sonnet 5.5 (`claude-sonnet-5-5`) | 2 | 2.50 | 4 | 0.10 | 10 | 1 / 5 |
| Claude Haiku 5.5 (`claude-haiku-5-5`), prompt up to 100K | 0.10 | 0.125 | 0.20 | 0.01 | 0.50 | 0.05 / 0.25 |
| Claude Haiku 5.5, prompt over 100K | 0.50 | 0.625 | 1 | 0.05 | 2.50 | 0.25 / 1.25 |

- Context window 1M tokens and 128K max output for all four; default effort is `medium` on Opus 5.5 and Haiku 5.5, `high` on Fable 5.2 and Sonnet 5.5; adaptive thinking; Opus 5.5 thinking is always on [V, models overview].
- Cache read is 0.025x base on Fable 5.2, 0.05x on Opus 5.5 and Sonnet 5.5, 0.1x elsewhere. Cache write is 1.25x (5 minutes) or 2x (1 hour) [V, pricing].
- Claude 4.6 and later models (except Haiku 5.5) include the full 1M window at standard per-token pricing. Haiku 5.5 is priced per request by prompt length, counting cache reads and writes toward the 100K threshold [V, pricing, "Long context pricing"].
- Current tokenizer yields about 30 percent more tokens than models before Opus 4.7. 1M tokens is roughly 2.5M Unicode characters [V, pricing and models overview].
- Thinking tokens are billed as output tokens: the `usage` reference describes "billed output tokens ... spent on internal reasoning" [V, https://platform.claude.com/docs/en/api/messages/create.md].
- Model ids are pinned snapshots; Opus 5.5 retirement is "not sooner than September 22, 2027", Sonnet 5.5 September 28, 2027, Haiku 5.5 October 7, 2027, Fable 5.2 November 9, 2027 [V, models overview].
- Fast mode (2x price on Opus 5.5: $8 / $40), data residency (`inference_geo: "us"` is 1.1x) and Priority Tier are not needed for the proof of concept [V, pricing].
- Tool use adds tokens: 286 system-prompt tokens with any tool on Opus 5.5, Sonnet 5.5 and Haiku 5.5; bash tool 325; text editor tool 974 [V, pricing]. Web search costs $10 per 1,000 searches; web fetch has no extra charge [V, pricing].
- Fable 5.2 and Mythos 5.2 are not required by the brief. Mythos is for verified organizations only [V, pricing].

### 3.2 Tool use [V]

Source: https://platform.claude.com/docs/en/agents-and-tools/tool-use/overview

- Client tools run in our application: the model returns `stop_reason: "tool_use"` with `tool_use` blocks, we run them and send `tool_result` blocks. Server tools (web search, web fetch, code execution, tool search) run on Anthropic's side.
- Anthropic-schema client tools exist (bash, text editor, memory, computer use); we execute them. For a repository analyser the tools should be our own deterministic extractors, which keeps the "AI proposes, deterministic tools verify" rule in `AGENTS.md`.
- Parallel tool calls are on by default and can be disabled with `tool_choice: {"type": "auto", "disable_parallel_tool_use": true}`.
- The SDKs offer a beta tool runner that drives the loop. In Rust we write the loop ourselves; it is a few dozen lines (request, execute `tool_use`, append `tool_result`, repeat until `end_turn`).
- Forced `tool_choice` (`any`, `tool`) returns a 400 on Fable 5.2, Opus 5.5 and Sonnet 5.5 according to the bundled `claude-api` skill reference (`shared/model-migration.md`, local file) [VC, not re-checked against the live page]. Structured outputs replace the forced-call pattern.

### 3.3 Structured outputs and their guarantees [V]

Source: https://platform.claude.com/docs/en/build-with-claude/structured-outputs

- `output_config.format` with `type: "json_schema"` returns schema-valid JSON in the text block; `strict: true` on a tool validates tool names and inputs. They can be combined. The page attributes the guarantee to constrained decoding.
- Available on every current model, on the Claude API and the other platforms. **Not available in Managed Agents** [V].
- Not guaranteed: (1) `stop_reason: "refusal"` (HTTP 200, billed, output may not match the schema); (2) `stop_reason: "max_tokens"` (output may be truncated); (3) capitalisation of `enum` and `const` values; (4) property order (required properties first).
- Unsupported schema features: recursive schemas, `oneOf`, `not`, numerical and string length constraints, `minItems` above 1, external `$ref`, regex lookahead and backreferences. Violations return a 400.
- Limits: 20 strict tools per request, 24 optional parameters in total, 16 union-typed parameters, 180 s compilation timeout, "Schema is too complex" 400s.
- First use of a schema adds compile latency; compiled grammars are cached 24 hours from last use. Changing `output_config.format` invalidates the prompt cache for that conversation. An extra system prompt is injected, so input tokens rise slightly.
- Incompatible with citations (400) and with prefill.
- Consequence for AppIntel: the fact-model schema must be shallow, non-recursive, without numeric bounds; validate the remaining constraints in Rust after parsing, and treat `refusal` and `max_tokens` as typed error outcomes.

### 3.4 Prompt caching economics [V]

Source: https://platform.claude.com/docs/en/build-with-claude/prompt-caching

- 5-minute default lifetime, refreshed on each use at no extra cost; 1-hour option via `"ttl": "1h"`. Up to 4 breakpoints; automatic caching (top-level `cache_control`) uses one slot. Render order tools, system, messages.
- Minimum cacheable prefix: 512 tokens on Fable 5.2, Opus 5.5, Sonnet 5.5 and Haiku 5.5. Shorter prompts silently do not cache.
- "A cache entry only becomes available after the first response starts." Parallel requests do not share a cache until the first response begins, so the repository prefix must be written by one call before fan-out.
- Invalidation: a change to tools, system, tool choice, images, thinking parameters or `output_config.effort` invalidates later layers. Changing top-level effort between turns can invalidate message-layer cache; per-message effort preserves it on supported models [V, https://platform.claude.com/docs/en/build-with-claude/effort].
- Break-even: a 5-minute write pays back after one read; a 1-hour write after two reads [V, pricing].
- Cached reads are not counted toward input tokens per minute (ITPM), cache writes are [V, rate limits].
- Verify hits with `usage.cache_read_input_tokens` and `usage.cache_creation_input_tokens`; a cache-diagnostics request field exists (`diagnostics.previous_message_id`) [V, API reference].

### 3.5 Batch processing [V]

Source: https://platform.claude.com/docs/en/build-with-claude/batch-processing

- 50 percent off input and output. Up to 100,000 requests or 256 MB per batch. Most batches finish within 1 hour; they expire after 24 hours (expired requests are not billed). Results are kept for 29 days.
- Caching works inside batches on a best-effort basis; the page quotes typical hit rates of 30 to 98 percent and recommends the 1-hour cache for shared context.
- Batch is not eligible for zero data retention. `max_tokens: 0` pre-warming is not supported in a batch.
- Fits scenarios A and C (independent calls). It does not fit an interactive tool loop (B), because each turn depends on the previous result.
- Batch queue limits: Start tier 200,000 requests in queue, 1,000 RPM [V, rate limits].

### 3.6 Context management [V]

- **Context window:** 1M tokens at standard price (Haiku 5.5 excepted). 400K tokens of source is about 1M characters, so a repository of roughly 800K tokens is the practical ceiling for putting it all in one request [A, derived from the 2.5M-characters-per-1M-tokens figure above].
- **Context editing** (beta header `context-management-2025-06-27`): `clear_tool_uses_20250919` clears old tool results above a trigger (default 100,000 input tokens, keeps the last 3 tool uses); `clear_thinking_20251015` clears thinking blocks. Clearing tool results invalidates the cached prefix from the cleared point on. Source: https://platform.claude.com/docs/en/build-with-claude/context-editing
- **Compaction** (server-side summaries, beta): on-demand compaction uses beta header `compact-2026-09-04`; a separate threshold form exists. Source: https://platform.claude.com/docs/en/build-with-claude/compaction
- **Memory tool** (`memory_20250818`): file-based memory we implement; combines with context editing [V, context-editing page].
- For the reasoning layer the cheaper control is our own: send extracted facts and slices, not raw files, and keep stage prompts small. Compaction and context editing are only needed for scenario B style loops.

### 3.7 Token counting [V]

Source: https://platform.claude.com/docs/en/build-with-claude/token-counting

- `POST /v1/messages/count_tokens`, free, separate rate limit (RPM 5,000 Start, 10,000 Build, 20,000 Scale). The count is an estimate; it does not use caching; it rejects server tools, the MCP connector and `url` or `file` sources.
- Use it to measure the repository token size per model before any paid run. It is itself an API call (free, but needs a key), so it was not used in this ticket.

### 3.8 Rate limits and spend limits for a new account [V]

Source: https://platform.claude.com/docs/en/api/rate-limits

- Tiers are now Start, Build and Scale, with monthly spend caps of $500, $1,000 and $200,000. New organizations "may start in the Evaluation tier, with limits below the standard limits"; the page does not state those numbers. Our tier is unknown [unverified for our account].
- Start tier per model: Opus 5.5 4,000 RPM, 2,000,000 ITPM, 400,000 OTPM; Sonnet 5.5 and Haiku 5.5 the same; Fable 5.2 4,000 RPM, 500,000 ITPM, 100,000 OTPM.
- ITPM is estimated at request start. A single 800K-token request would exceed the Fable 5.2 Start-tier ITPM of 500,000 [A, inference from the figures]; 400K fits.
- Ramp limits cap how fast usage on a model can grow; a sharp increase returns 429 `ramp_limit_exceeded`. Batches are exempt.
- Hitting the tier cap returns 429 with no `retry-after`; hitting a limit we set ourselves returns 400. Set our own monthly spend limit under the Console "Spend limits" page (it cannot exceed the tier cap): a hard $100 guard for the evaluation [P].

### 3.9 Repeatability controls [V]

- `temperature`, `top_p`, `top_k` are removed in API version `2026-10-21` and any request that sends them returns 400 on every model. Source: https://platform.claude.com/docs/en/api/versioning
- The `POST /v1/messages` reference lists top-level fields `max_tokens, messages, model, cache_control, container, diagnostics, inference_geo, metadata, output_config, service_tier, speed, stop_sequences, stream, system, thinking, tool_choice, tools` and others, with no `seed` and no `temperature` (I downloaded the reference page text and searched it). Source: https://platform.claude.com/docs/en/api/messages/create.md
- I found no statement in the pages above that guarantees identical output for identical input. [unverified: absence of a guarantee elsewhere]
- Controls that remain: pinned model id (ids are pinned snapshots), fixed `effort`, schema-constrained output, `strict` tools, short bounded prompts, deterministic tool results, stop sequences, `max_tokens`. Consistency across repeated runs must therefore be **measured** (the brief already lists it as an evaluation dimension), not assumed.

### 3.10 Recording and replaying responses in tests [P]

I found no official record and replay facility in the documentation read. Proposal:
- Hide the API behind one `trait LlmClient` with `complete(request) -> response`.
- Cassette store keyed by SHA-256 of the canonical request body (sorted keys, no timestamps), storing the full response including `usage`. Replay mode errors on a missing key; record mode needs an explicit environment flag and an explicit user approval, because it spends money.
- Cache-stability bonus: the same canonical form discipline that makes cassettes stable also keeps prompt-cache prefixes byte-identical.
- The schema compile latency and `usage` fields are part of the stored response, so cost tests run offline.

## 4. Cost model

### 4.1 Formulas (all values per run, USD)

Prices `p_in, p_w, p_r, p_out` are per MTok from section 3.1; `w` is the 5-minute write price unless TTL is 1 hour. Batch multiplies the total by 0.5 [V, stacks with caching per pricing page].

**A. Claude alone.** The repository (R tokens) is the cached prefix; N questions each add u new input tokens and o output tokens (thinking included).
`cost_A = [ R*(w + (N-1)*(h*p_r + (1-h)*w)) + N*u*p_in + N*o*p_out ] / 1e6`

**B. Claude with tools.** T turns. Context before turn t grows linearly from c0 to cmax (context editing or compaction keeps it bounded). Each turn reads the previous context (hit with probability h, otherwise rewritten), writes d new tokens (tool result) and produces o tokens.
`cost_B = sum_t [ c_t*(h*p_r + (1-h)*w) + d*w + o*p_out ] / 1e6`

**C. Staged pipeline over pre-extracted facts.** One overview call (overview_in tokens in, overview_out out, uncached), then N stage calls each with a shared cached prefix P (rules, schema, glossary) and a unique fact slice U, producing o tokens of structured output.
`cost_C = [ overview_in*p_in + overview_out*p_out + P*(w + (N-1)*(h*p_r + (1-h)*w)) + N*U*p_in + N*o*p_out ] / 1e6`

For Haiku 5.5 the price row (up to or over 100K) is chosen per request from the prompt length.

### 4.2 Assumptions [A]

All of these are assumptions of this document; none was measured.

| Parameter | Value | Reasoning |
|---|---|---|
| Mid-size repository R | 400,000 tokens | roughly 1M characters, in the range of tens of thousands of lines; the real number must come from `count_tokens` per model |
| A: questions N, new input u, output o | 20, 2,000, 6,000 | about one question per analysis area or requirement group; output includes thinking |
| A: cache hit ratio h | 0.9 | sequential calls inside the 5-minute window; first call writes |
| B: turns T, c0, cmax, d, o | 60, 15,000, 150,000, 3,000, 1,500 | exploratory loop; context editing keeps the window under 150K |
| B: hit ratio h | 0.95 | consecutive turns within seconds of each other |
| C: stage calls N, prefix P, slice U, output o | 30, 10,000, 15,000, 3,000 | about one call per requirement or analysis stage; overview over 60,000 tokens of extracted facts, 6,000 out |
| C: hit ratio h | 0.8 | shared prefix, some calls outside the TTL |
| TTL | 5 minutes | switch to 1 hour (write price x1.6) if calls are spread out |
| Effort | model default | cost rises with effort; every effort level changes output tokens |

Not modelled: failed and retried calls, schema compile latency, refusals, `count_tokens` (free), web search, fast mode, Managed Agents runtime ($0.08 per session-hour [V, pricing]), data residency.

### 4.3 Worked scenarios (default assumptions)

| Model | A alone | A batch | B tools | C staged | C batch |
|---|---|---|---|---|---|
| Fable 5.2 | 18.09 | 9.04 | 8.82 | 8.65 | 4.32 |
| Opus 5.5 | 9.73 | 4.86 | 4.88 | 4.35 | 2.17 |
| Sonnet 5.5 | 4.86 | 2.43 | 2.44 | 2.17 | 1.09 |
| Haiku 5.5 | 1.39 | 0.69 | 0.44 | 0.11 | 0.05 |

Reading: B looks cheaper than A only because the assumed loop never puts the whole repository in context. If the agent has to read most of the code, B approaches A (sensitivity below). C is cheapest because the expensive reading is done by deterministic extractors before any model call. That is the result of the assumptions, not evidence that the architecture is more accurate.

### 4.4 Sensitivity to repository size (scenario A, standard)

| R (tokens) | Fable 5.2 | Opus 5.5 | Sonnet 5.5 | Haiku 5.5 |
|---|---|---|---|---|
| 100,000 | 8.36 | 4.35 | 2.18 | 0.59 |
| 400,000 | 18.09 | 9.73 | 4.86 | 1.39 |
| 800,000 | 31.06 | 16.90 | 8.45 | 2.45 |

### 4.5 Sensitivity to cache hit ratio

Scenario A, Opus 5.5, R = 400K: h = 0 gives $42.56; 0.5 gives $24.32; 0.9 gives $9.73; 1.0 gives $6.08. A broken cache (silent invalidation, parallel fan-out before the first write) multiplies the cost by about 4.4.
Scenario B, Opus 5.5: h = 0 gives $27.45; 0.5 gives $15.57; 0.95 gives $4.88; 1.0 gives $3.69.

### 4.6 Sensitivity to the number of calls

Scenario B (Opus 5.5 / Sonnet 5.5): T = 30 gives $2.44 / $1.22; 60 gives $4.88 / $2.44; 120 gives $9.76 / $4.88; 200 gives $16.26 / $8.13.
Scenario C (Opus 5.5 / Sonnet 5.5 / Haiku 5.5): N = 10 gives $1.71 / $0.86 / $0.04; 30 gives $4.35 / $2.17 / $0.11; 60 gives $8.29 / $4.15 / $0.21; 100 gives $13.56 / $6.78 / $0.34.

### 4.7 What fits in $100

Runs affordable at default assumptions (floor of 100 / cost):

| Model | A | A batch | B | C | C batch |
|---|---|---|---|---|---|
| Fable 5.2 | 5 | 11 | 11 | 11 | 23 |
| Opus 5.5 | 10 | 20 | 20 | 23 | 46 |
| Sonnet 5.5 | 20 | 41 | 41 | 46 | 92 |
| Haiku 5.5 | 72 | 144 | 227 | 910 | 1,821 |

Example plan of 4 configurations (A, B, a second tool-agent variant costed like B, C) x 3 repositories x 3 repeats = 36 runs [A, the brief's four baselines are not named in the ticket]:
- All Opus 5.5, standard: about $214. Does not fit.
- All Sonnet 5.5, standard: about $107. Does not fit with any reserve.
- A, B, B' on Sonnet 5.5 plus C on Opus 5.5: about $127. Does not fit.
- Sonnet 5.5 with batch for A and C (B cannot be batched): about $76. Fits, leaving about $24 for calibration and reruns.
- Haiku 5.5 for all 36 runs: under $10, but quality on code understanding is not established by this research.

Proposed discipline [P]: spend at most 20 percent of the $100 on a pilot (one repository, one run per configuration, `usage` logged), re-run the model with the measured token counts and hit ratios, then freeze the plan. Use a Console spend limit of $100 as the hard stop.

## 5. Calling Claude from Rust

### 5.1 Official options [V]

Source: https://platform.claude.com/docs/en/cli-sdks-libraries/overview

- Official client SDKs: Python, TypeScript, C#, Go, Java, PHP, Ruby, plus the `ant` CLI and a Terraform provider. Latest versions listed on 2026-12-08: Python 2.18.0, TypeScript 1.18.0, C# 13.18.0, Go 2.19.0, Java 3.18.0, PHP 1.18.0, Ruby 2.18.0, `ant` CLI 2.17.0. **Rust is not listed.**
- Each SDK major sends one API version header by default; the current API version is `2026-10-21` [V, https://platform.claude.com/docs/en/api/versioning].

### 5.2 Raw HTTP [V]

The documented request is `POST https://api.anthropic.com/v1/messages` with headers `x-api-key`, `anthropic-version: 2026-10-21` and `content-type: application/json` (cURL examples on the token-counting and tool-use pages). Beta features add an `anthropic-beta` header. This is the proposed route (see recommendation). Rust work needed: serde request and response types for the subset we use (messages, content blocks, `tool_use`, `tool_result`, `usage` with cache fields, `stop_reason` including `refusal` and `max_tokens`), SSE streaming (needed for large `max_tokens`; the bundled skill says SDKs require streaming for very large outputs [VC]), retry on 408, 409, 429 and 5xx honouring `retry-after`, and typed handling of the spend-cap 429 that has no `retry-after`.

### 5.3 Community crates [V for metadata, source read for one]

Examined by the crates.io API, docs.rs, the GitHub API and one source file read as text. Nothing was built or run.

| Crate | Version, date | License | Repository and commit | Findings |
|---|---|---|---|---|
| `anthropic-ai-sdk` | 0.2.27, 2026-01-11 | MIT | https://github.com/katsuhirohonda/anthropic-sdk-rs at `d286c901ff8a57f6fa0eb13d5b810c875b839a3d` (18 stars, last push 2026-01-11); 50,972 total and 6,367 recent downloads | Self-described "unofficial". Source `anthropic-ai-sdk/src/types/message.rs`: `Usage` has only `input_tokens` and `output_tokens` (no cache fields); no `cache_control`, no `output_config`; `Thinking` supports only `type: enabled` with `budget_tokens`, which current models reject (bundled skill table) [VC]; sends `temperature`; default API version `2023-06-01`; docs example uses `claude-3-7-sonnet-latest`. Covers messages, streaming, batches, models, files, admin API |
| `anthropic_rust` | 0.1.3, 2025-09-04 | MIT | crate metadata points to https://github.com/anthropics/anthropic-sdk-rust, but the GitHub API returned 404 for that path on 2026-12-08 [unverified why; private, moved or deleted] | 49 recent downloads. Not examined further. Do not assume it is official: the SDK page lists no Rust SDK |
| Others (`anthropic-rs-sdk`, `anthropic-api`, `api_claude`, `anthropik`, `anthropic-rust-sdk`) | not verified | not verified | not examined | Seen only in a web search listing; the search summary calls all of them community-maintained, several early-stage. Not examined in source |

Conclusion: reuse is not possible without forking. A fork would have to add cache usage fields, `output_config`, adaptive thinking and current model ids, i.e. most of the surface we need. The typed surface we actually use is small, so owning it is cheaper.

### 5.4 Claude Agent SDK versus direct integration [V]

Source: https://code.claude.com/docs/en/agent-sdk/overview.md

- The Agent SDK is a Python and TypeScript library that "runs the Claude Code binary" and provides built-in file, shell and web tools, hooks, subagents, MCP, permissions and sessions. For other languages the page says to run the CLI as a subprocess with `-p --output-format json`.
- Auth: the page says third-party developers may not offer claude.ai login or rate limits unless approved; use API key authentication. Terms are Anthropic's Commercial Terms.
- What it adds over a direct integration: a finished agent loop with filesystem tools, context management and sessions. What we lose: control of the prompt and cache layout, a stable per-request record for replay tests, a typed `usage` stream per call, and the ability to run the deterministic extractors as the only tools. Run from Rust it would also add a Node or Python runtime dependency [A].
- Proposal [P]: do not build the reasoning layer on it. Use Claude Code or the Agent SDK only as the "Claude with tools" **baseline** in evaluation, since that is what a developer would actually do. Billing for that baseline goes through an API key, not the subscription [V, the note above], so it counts against the $100.
  - **Superseded (2026-12-10, noted under decision 0014):** decision 0012 runs the A and C baselines on subscription-authenticated Claude Code in headless mode, so they do not count against the API budget. The terms reading behind that choice is in `../../evaluation/acceptance-criteria.md` §1, "Terms". The [V] above verified what the Agent SDK page says about third-party products. It did not establish that a developer's own headless baseline runs must be billed through an API key. AppIntel itself still calls Claude only with an API key.
- Managed Agents: tokens at normal prices plus $0.08 per session-hour; no batch discount; structured outputs not available [V, pricing and structured-outputs pages]. Not needed for the PoC.

## 6. Repositories and paths examined

| Item | Version or commit | Path or URL |
|---|---|---|
| Anthropic documentation (all pages cited above) | fetched 2026-12-08, no version | https://platform.claude.com/docs/en/ |
| API reference text for `POST /v1/messages` | fetched 2026-12-08 | https://platform.claude.com/docs/en/api/messages/create.md |
| `anthropic-ai-sdk` community crate | 0.2.27, commit `d286c901ff8a57f6fa0eb13d5b810c875b839a3d` | `anthropic-ai-sdk/src/types/message.rs`, `anthropic-ai-sdk/src/client.rs` in https://github.com/katsuhirohonda/anthropic-sdk-rs |
| Official SDK repositories (Python, TypeScript, Java, Go, Ruby, C#, PHP) | not examined | listed in the bundled skill's `shared/live-sources.md`; no source read because Rust is the target language |
| Claude Agent SDK repositories | not examined | https://github.com/anthropics/claude-agent-sdk-python, https://github.com/anthropics/claude-agent-sdk-typescript (linked from the Agent SDK page) |

## 7. Reusable parts

- The Anthropic wire format is documented and stable per API version (existing and output parameters are preserved within a version [V, versioning page]); our own serde types can track it.
- The Message Batches API, `count_tokens` and structured outputs are reusable as they are, over HTTP.
- The cost model above can become a small test-time calculator fed by recorded `usage` values.
- Nothing in the community Rust crates is worth reusing beyond reading its type layout.

## 8. Licenses

- `anthropic-ai-sdk`: MIT [V, crates.io API and GitHub API]. `anthropic_rust`: MIT per crate metadata [V].
- Agent SDK: governed by Anthropic's Commercial Terms of Service, except components with their own LICENSE [V, Agent SDK page].
- Using the API is governed by Anthropic's commercial terms; terms review for sending customer source code to a third party belongs to the threat-model ticket, not here.

## 9. Limits and risks

1. **Cost estimates are assumptions.** The two largest drivers are not measured: repository token count (use `count_tokens` per model) and the number of agent turns and reads. Cache hit ratio can turn a $10 run into a $42 run (section 4.5).
2. **Cache fragility.** Writes are not visible to concurrent requests until the first response starts; changing effort, tools, tool choice or `output_config.format` invalidates prefixes. Fan-out stages must wait for a warm-up call.
3. **Haiku 5.5 price step at 100K tokens per request**, so a "cheap model over the whole repository" plan is not cheap.
4. **No sampling controls or seed**; repeated-run consistency is a measured property and may be poor on open-ended stages. Constrained output helps format, not content.
5. **Structured outputs limits** (no recursion, no numeric bounds, enum casing, refusal and truncation exceptions, complexity ceiling).
6. **Refusals.** `stop_reason: "refusal"` is an HTTP 200; security-adjacent repository content may trigger it. The bundled skill reference says Fable 5.2, Opus 5.5 and Sonnet 5.5 support a server-side fallback beta [VC, not re-checked]. Needs a typed outcome in the evidence model.
7. **Prompt injection and data egress.** Analysed repositories are untrusted input and are sent to Anthropic. Batch is not zero-data-retention eligible [V]; structured outputs are ZDR-qualified except for Covered Models [V]. Fable 5.2 may require 30-day retention per the bundled skill [VC]. Left to the threat-model ticket.
8. **Rate limits for a new account** may be below the Start tier (Evaluation tier, numbers not published on the page read). A 400K-token first request may not be possible there.
9. **API drift.** Beta headers and model ids change quickly (examples seen: structured-outputs moved out of beta, `compact-2026-09-04`, new API version 2026-10-21 removing sampling parameters). Pin the `anthropic-version` header and model ids, and keep cassettes tagged with both.
10. **Community crates are stale or incomplete** (section 5.3); maintaining our own HTTP client costs a few days of work [A].

## 10. Evidence links

- Pricing: https://platform.claude.com/docs/en/about-claude/pricing
- Models overview: https://platform.claude.com/docs/en/models/overview
- Rate limits: https://platform.claude.com/docs/en/api/rate-limits
- Prompt caching: https://platform.claude.com/docs/en/build-with-claude/prompt-caching
- Structured outputs: https://platform.claude.com/docs/en/build-with-claude/structured-outputs
- Batch processing: https://platform.claude.com/docs/en/build-with-claude/batch-processing
- Token counting: https://platform.claude.com/docs/en/build-with-claude/token-counting
- Context editing: https://platform.claude.com/docs/en/build-with-claude/context-editing
- Compaction: https://platform.claude.com/docs/en/build-with-claude/compaction
- Effort: https://platform.claude.com/docs/en/build-with-claude/effort
- Tool use: https://platform.claude.com/docs/en/agents-and-tools/tool-use/overview
- API versions: https://platform.claude.com/docs/en/api/versioning
- Create a message (reference): https://platform.claude.com/docs/en/api/messages/create.md
- SDKs and libraries: https://platform.claude.com/docs/en/cli-sdks-libraries/overview
- Agent SDK: https://code.claude.com/docs/en/agent-sdk/overview.md
- Community crate metadata: https://crates.io/api/v1/crates/anthropic-ai-sdk, https://crates.io/api/v1/crates/anthropic_rust, https://github.com/katsuhirohonda/anthropic-sdk-rs

## 11. Recommendation

1. **Features [P]:** build the reasoning layer on the Messages API with a hand-written bounded tool loop whose tools are our deterministic extractors; require `output_config.format` for every stage output and `strict: true` for tool inputs; put the stable rules and schema first and the volatile slice last, with explicit cache breakpoints; log every `usage` field per call; run independent stages through the Batch API when latency does not matter.
2. **Rust [P]:** own a thin HTTP client (`reqwest` and serde) behind an `LlmClient` trait with pinned `anthropic-version` and model ids; do not depend on a community crate; do not use the Agent SDK in the product path.
3. **Models [P]:** treat model choice per stage as an evaluation variable. For planning, Opus 5.5 is the documented general starting point and Sonnet 5.5 the cost-saving option [V, models overview recommends starting with Opus 5.5]. Fable 5.2 doubles the Opus price for demanding work and should be tested only where Opus at higher effort falls short.
4. **Repeatability [P]:** pin model ids and effort, run repeated runs only for the consistency dimension, and record cassettes so non-model logic is tested offline for free.
5. **Budget [P]:** do not pay for the full 36-run plan on Opus. Use a $100 Console spend limit, a pilot of about $20, batch for stages that allow it, Sonnet 5.5 for the baselines, and decide on the final plan from measured token counts.
6. **Before any spend:** the user must approve, per `AGENTS.md`; the first step would be the free `count_tokens` calls to size the chosen repositories.

## 12. Remaining uncertainty

- Real token size of the chosen evaluation repositories on the current tokenizer (needs `count_tokens`, an API call).
- Realistic agent turns and tokens for "Claude with tools" on real repositories (the largest swing in scenario B).
- Achievable cache hit ratio in practice, including inside batches (the page says 30 to 98 percent).
- Which usage tier the new account starts in and its Evaluation-tier limits.
- Whether output consistency across repeated runs is acceptable without sampling controls; this is an experiment, not a documentation question.
- Whether `anthropic_rust` is an official, moved or withdrawn project (its repository path returned 404); the other listed crates were not examined.
- Fable 5.2 and refusal-fallback details were taken from the bundled skill reference, not re-fetched from the live pages.
- Four baselines are not named in the ticket; the example plan assumes A, B, a second tool-agent variant, and C.
- Quality per dollar: this document prices the options; it says nothing about which is more accurate.
