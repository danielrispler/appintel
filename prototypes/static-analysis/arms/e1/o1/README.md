# O1 tuning arm for E1 (#75)

O1 uses Opengrep 2.1.0 for TS/JS interfile taint analysis. The local rules cover request and session APIs, Zod validation, JSX props, server actions, tRPC callbacks, call arguments, object property values, and selected SDK calls. Each repository is scanned on its first candidate. Each candidate receives the number of native findings for that repository before anchoring and every emitted path whose first and last points lie inside its supplied half-open spans.

## Build and run on macOS arm64

From `prototypes/static-analysis/`, using the prepared 2.1.0 binary and Apple's Python 3.9.6. Building emits the ruleset from the shared catalogue. The single-command runner generates the same ruleset in its new output directory.

```sh
T=/Users/danielrispler/work/appintel-e12-tuning
export OPENGREP=/Users/danielrispler/work/appintel-e12-tools/opengrep/opengrep
W=$(mktemp -d)
python3 -IB arms/e1/o1/rules.py > "$W/rules.json"
arms/e1/o1/run.sh "$T/corpus" "$T/candidates_tuning.jsonl" "$W/run"
python3 -IB arms/e1/o1/score.py "$T" "$W/run" "$W/results"
```

The runner writes scorer input to `rows.jsonl`. The score command invokes the repository's E1 scorer per repository and pooled. It also runs the HTTP matcher on the two tuning X outputs and calls the stitch scorer. To reproduce the cost measurement, run the following alone on the Mac. It runs the same entry point in a new process group and writes elapsed times, candidate IDs and 100 ms RSS samples to `cost.json`.

```sh
python3 -IB arms/e1/o1/measure.py "$T/corpus" "$T/candidates_tuning.jsonl" "$W/measured"
python3 -IB arms/e1/o1/test_arm.py
python3 -IB arms/e1/o1/test_http.py
sandbox-exec -D "SCRATCH=$(cd "$W" && pwd -P)" -f arms/e1/prerun.sb \
  /usr/bin/python3 -IB methods/e1/http_match.py raw/X/seanotes/pred.jsonl seanotes web web "$W/pairs.jsonl"
```

The matcher accepts a repository and its client and API component names from the lock. It reads the X outbound method and URL template and each route's method and path. It keeps case and query text, ignores X's inferred target, and emits every matching unit pair, including ambiguous suffixes. Both tuning applications put clients and routes in the `web` component.

## Tuning evidence

| Repository | Credited / positive | Cross-file credited | False confirmations / evaluable negatives | Evaluable |
|---|---:|---:|---:|---:|
| Codu | 2/8 | 1/7 | 0/5 | 13/13 |
| SeaNotes | 0/4 | 0/4 | 0/5 | 9/9 |
| Pooled | 2/12 | 1/11 | 0/10 | 22/22 |

| Stratum | Codu | SeaNotes | Pooled |
|---|---:|---:|---:|
| P2 credited | 0/3 | 0/3 | 0/6 |
| P4 credited | 0/3 | 0/0 | 0/3 |
| P6 credited | 2/2 | 0/1 | 2/3 |
| N1, N2, N3, N4, N5 false confirmations, each | 0/1 | 0/1 | 0/2 |

P1, P3 and P5 had no tuning positives. Ten positives were missed. Both N2 negatives were evaluable. All 22 candidates had pre-filter hits. Drift was 10/12. Precision derived from strict credits divided by confirmations was 2/2. E1's scorer reports recall and FCR directly. Its saved ratios include Wilson intervals. [Pooled score](../../../results/tuning/o1-tuning.json) · [Codu](../../../results/tuning/o1-codu.json) · [SeaNotes](../../../results/tuning/o1-seanotes.json)

**R2 evidence.** On E1-T-005, Opengrep traced the Zod result at `app/actions/subscribeNewsletter.ts:40:40` through the call at 40:11 and the parameter at `server/lib/newsletter.ts:28:3` to the serialised property at 43:11. E1-T-012 has a three-node intra-function trace. The scorer credits both. [Native anchored traces](../../../raw/O1/codu/anchored-traces.jsonl) · [Scorer-format paths](../../../raw/O1/codu/rows.jsonl)

The HTTP matcher predicted 3 Codu pairs and 11 SeaNotes pairs. Codu had zero roster calls. SeaNotes had two eligible internal pairs, both recovered, giving pair precision 2/2 and recall 2/2. The scorer ignored the other 12 predictions outside the tuning rosters. H11 concerns the held-out storefront/API system. [HTTP scores](../../../results/tuning/o1-http-tuning.json)

The measured run on macOS 27.2.1 arm64 returned the first answer in **54.933 s** and the next ten in **2.561 s**, including SeaNotes' first scan. Peak process-group RSS was **2,149.55 MiB**. The installed engine is **167.40 MiB**. The sampler saw no other experiment engine or JVM and no descendants outside the measured group. Opengrep builds its graph inside the scan. Each repository's diagnostics separately time input preparation, the native scan, and loading and archiving the result. [Cost samples](../../../raw/O1/cost.json)

Setup, development, tuning, scoring and verification took about **21 minutes** on 2026-12-10, 13:45–14:06 UTC. The supplied draw contains 10 tuning negatives, two more than section 4.5's allocation. All 22 supplied candidates were scored. Codex built the arm as assigned, a departure from the Claude Code builder envisaged in section 14.

## Engine settings and limits

- Record **`interfile_depth: -1`** before release. The depth-4 tuning probe reported a truncated search on SeaNotes. The final value removes that limit. The engine runs with `--enable-interfile --dataflow-traces --json` and every rule sets `taint_interfile: true`.
- The Seatbelt worker denies network and corpus writes, rejects project dependencies and executes only the pinned native engine and the system Python interpreter. The scan gets byte-identical in-scope sources and static package/tsconfig/jsconfig metadata in scratch. The manifest distinguishes scanned targets from those omitted by the interfile graph. Codu's tsconfig excludes six Lambda files. The two tuning repositories have 387 and 164 in-scope targets respectively.
- The catalogue constrains exact sanitizer inputs. Import patterns cover common aliases, Web Crypto uses an explicit built-in receiver, and prefix truncation requires an inferred string plus literal bounds. Complex aliasing, shadowing and dynamic bounds limit these patterns. The CLI selects one trace per finding and deduplicates by sink within a rule. An absent anchored path can therefore reflect lost coverage. [Shared catalogue](../../../methods/e1/README.md) · [Pinned trace encoder](https://github.com/opengrep/opengrep/blob/v2.1.0/src/reporting/Core_json_output.ml)
- Opengrep 2.1.0 is LGPL-2.1 and supplies parsing, interfile analysis and traces. The macOS arm64 executable SHA-256 is `0beb60121c3f1702c0aee34c0a7ca02599902f16676f54e4a95f317838f19bdd`. The adapter uses Python 3.9.6 and its standard library (PSF licence), local rules and the system Seatbelt launcher. [Engine licence](https://github.com/opengrep/opengrep/blob/v2.1.0/LICENSE)
