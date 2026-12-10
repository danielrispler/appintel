# E2 combination T

Native Rust extractor for experiment #76. The TS and TSX queries collect declarations, imports, exports, accesses and call sites. The extractor follows lexical bindings, re-exports, workspace packages and simple constructor returns. Rules use those bindings to recognize framework APIs. Each selected checkout runs in a separate macOS Seatbelt process with no network or repository writes. The Python launcher supplies the kit's source scope and the names of regular files. Labels and sample ranks are used only by the scorer.

## Reproduce on macOS

Run from the worktree root with zsh, Cargo, a C compiler and Python 3.9 or newer. Only the build may need to download dependencies.

```zsh
cd prototypes/static-analysis
cargo build --release --locked --manifest-path arms/e2/t/Cargo.toml
python3 -I -B arms/e2/t/tests/smoke.py
tuning=/Users/danielrispler/work/appintel-e12-tuning
python3 -I -B methods/e2/run_t.py "$tuning/corpus" raw/T --repos codu seanotes
mkdir -p results
python3 -I -B scorer/e2.py --gold "$tuning/gt/facts.jsonl" \
  --completion "$tuning/gt/completion.jsonl" --sample-dir labelling/sample \
  --repos codu,seanotes --pred <(cat raw/T/{codu,seanotes}/pred.jsonl) \
  --manifest <(cat raw/T/{codu,seanotes}/manifest.jsonl) --out results/e2-t-tuning.json
```

Each repository output contains `pred.jsonl`, `manifest.jsonl` and `declarations.jsonl`. The last contains raw declaration spans before identity deduplication. A tree containing a syntax error gets `parse_error` and emits no facts. Query coordinates are converted from UTF-8 bytes to one-based Unicode code points. The synthetic smoke test exercises nested and repeated Express mounts, CommonJS, renamed defaults across a workspace barrel, aliases, RTK Query, tRPC, Prisma transactions, SDKs, lexical shadowing, Unicode spans and overloads.

## Pinned dependencies

| Crate | Version | Licence | Use |
|---|---|---|---|
| tree-sitter | 0.27.2 | MIT | Native parsing and structural queries |
| tree-sitter-typescript | 0.23.2 | MIT | TypeScript and TSX grammars, including JS/JSX syntax |
| oxc_resolver | 11.25.0 | MIT | Module resolution with tsconfig paths, baseUrl, package exports and extension aliases |
| glob | 0.3.4 | MIT or Apache-2.0 | Workspace membership patterns |
| serde_json | 1.0.157 | MIT or Apache-2.0 | JSON inputs and scorer output |

Cargo.lock pins transitive dependencies. The measured build used rustc 1.99.0.

## Tuning result

Pooled codu and seanotes scores. Precision uses resolved predictions. Recall uses eligible gold. Parentheses give the scorer's 95% Wilson intervals, rounded to three decimals. Full precision, per-repository scores, coverage and type-dependent subsets are in [the scorer output](../../../results/e2-t-tuning.json).

| Class | Matched | Resolved predictions | Eligible gold | Precision (95% CI) | Recall (95% CI) |
|---|---:|---:|---:|---|---|
| Route handler | 9 | 9 | 9 | 1.000 (.701–1.000) | 1.000 (.701–1.000) |
| Server action | 2 | 2 | 2 | 1.000 (.342–1.000) | 1.000 (.342–1.000) |
| ORM site | 121 | 121 | 121 | 1.000 (.969–1.000) | 1.000 (.969–1.000) |
| Environment key | 30 | 30 | 30 | 1.000 (.886–1.000) | 1.000 (.886–1.000) |
| Outbound call | 17 | 20 | 17 | .850 (.640–.948) | 1.000 (.816–1.000) |
| Cross-file call edge | 57 | 57 | 60 | 1.000 (.937–1.000) | .950 (.863–.983) |
| Same-file call edge | 15 | 15 | 15 | 1.000 (.796–1.000) | 1.000 (.796–1.000) |
| External call edge | 137 | 145 | 145 | .945 (.895–.972) | .945 (.895–.972) |
| Import resolution | 175 | 175 | 175 | 1.000 (.979–1.000) | 1.000 (.979–1.000) |

Wall clock for the tuning work was about 14 minutes (2026-12-10, first recorded setup time 13:23:51 UTC to final score at 13:37:59 UTC). All 60 sample files parsed, all applicable file-class pairs were complete, and there were zero contradictory predictions. Across the full in-scope checkouts, 549 of 551 files parsed. The two syntax errors were in unsampled codu files.

Three additional codu tRPC predictions count against outbound precision. Amendment A2 records that early tuning labels may omit these calls. All 121 eligible tuning ORM sites are Drizzle. The synthetic tests cover Prisma, Express mounts and RTK Query. Routes, actions and outbound calls each have fewer than 20 eligible tuning examples.

The scorer assigned 62 unresolved predictions and two unresolved gold edges to the cross-file population. Three eligible target methods on a parameter with a database interface remain unresolved. Eight external edge disagreements concern methods reached through Zod's default import. T preserves the syntactic default export path. Caller-provided types, runtime-selected SDKs and dynamically computed URLs or mounts can remain unresolved. The raw identity check on these two repositories reports 121 colliding definitions out of 6,067 (1.994%, Wilson 95% CI 1.672–2.378%). Repeated callback names in anonymous object literals are one source of collisions. These are tuning diagnostics. The runner owns R2, the cross-corpus identifier guard, held-out scoring and the frozen decision.
