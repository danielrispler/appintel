# Joern personal-data flow experiment (throwaway prototype)

Prototype for issue #45. Results and interpretation are in
`docs/research/technical/joern-on-representative-repositories.md`. This is not product code.

## Files

| File | What it is |
|---|---|
| `labelled-flows.tsv` | The hand-labelled reference: 29 personal-data flows (10 juice-shop, 19 otel-demo across four services). File and line ranges are 1-based, relative to the directory each CPG was built from. `source_code` and `sink_code` are regexes that the matched source node and sink argument must satisfy. `expect` is `visible` (a code path exists), `framework` (no application code path) or `exception` (flows through a thrown error). |
| `env.sh` | Paths: JDK 21, Joern install, source copies, CPG and output directories. Edit for your machine. |
| `build.sh <name> <language>` | `joern-parse` one source tree to `$CPG/<name>.bin`, recording wall time, peak RSS and CPG size. |
| `flows.sc`, `query.sh <name> <js\|go\|csharp\|ruby> [depth] [request\|name\|all]` | Bulk mode: all sources of a set against every sink of each category (`reachableByFlows`). Writes JSON Lines with file, line, method and code per path element. |
| `verify.sc`, `verify.sh <name> [depth] [lineOffset]` | Targeted mode: one `reachableByFlows` query per labelled flow, from the nodes at the labelled source to the arguments at the labelled sink. This is the "confirm this hypothesis" shape. Use `lineOffset 1` for C# CPGs (0-based lines). |
| `match.py` | Scores bulk output against the labels (`--max-steps N` drops long paths, `--unmatched N` prints a sample of unlabelled flows for manual false-positive review). |
| `show_paths.py` | Prints the shortest path per label from `verify-*.jsonl`. |
| `server_query.sh` | On-demand path: load a saved CPG once into `joern --server` on localhost with basic auth, then time targeted queries over `POST /query-sync`. |

## Reproduce

1. Install Joern v4.0.705 (`joern-cli-macos-arm64.zip`, sha512 from the release page) and a JDK 21. On macOS the launchers call `greadlink`; `env.sh` puts a shim directory first on `PATH` (`shim/greadlink` runs `exec /usr/bin/readlink "$@"`).
2. Copy the sources (read-only inputs; nothing in them is built or executed):
   `juice-shop` (whole repository without dot-directories) and the otel-demo services `src/payment`, `src/checkout`, `src/accounting`, `src/email` as `otel-payment`, `otel-checkout`, `otel-accounting`, `otel-email`.
3. Build: `./build.sh juice-shop jssrc`, `./build.sh otel-payment jssrc`, `./build.sh otel-checkout golang`, `./build.sh otel-accounting csharpsrc`, `./build.sh otel-email rubysrc`.
4. Targeted: `./verify.sh juice-shop 4`, ..., `./verify.sh otel-accounting 4 1`; then `python3 -I show_paths.py $OUT/verify-*-d4.jsonl`.
5. Bulk: `./query.sh juice-shop js 4 request`, etc.; then `python3 -I match.py labelled-flows.tsv juice-shop $OUT/flows-juice-shop-d4-request.jsonl --unmatched 15`.

The scripts `cd` into `$OUT` because `importCpg` writes a `workspace/<name>.bin/` copy of the CPG into the current directory.

## Known limits of the harness

- Path elements carry only a start line and column. The scripts do not normalise columns: JS/TS and C# columns are 0-based, Go columns are 1-based, and C# lines are 0-based.
- `flows.sc` truncates element code to 160 characters, so `match.py` can miss a bulk flow whose sink argument is a long object literal (P1 in bulk mode). Targeted mode does not have this problem.
- Source and sink definitions are deliberately simple: what a rules pack would maintain per framework, not per repository.

## Correction (2026-12-10, decision 0014)

The review found further limits of this harness. The details are in the research document's "Correction" section, and the confirmation experiment is redone in "E1: dataflow confirmation on Next.js, Express, Prisma and Drizzle" (#75).

- **No negatives.** `labelled-flows.tsv` has no negative pairs, so the false-confirmation rate is unknown.
- **Loose source match.** `verify.sc` keeps every regex-matched source node in the labelled range (up to 71, for J4) and reports the shortest flow from any of them. A confirmation may therefore not touch the labelled variable.
- **Pass-through semantics.** `verify.sc` uses `DefaultSemantics()`, which passes values through unmodelled calls. J2 is confirmed through `sanitizeSecure`, so hashing and sanitising are not distinguished.
- **No receiver filter.** `verify.sc` lacks the `argumentIndex >= 1` filter that `flows.sc` applies to sinks.
- **Untested path length.** The 20-step limit was not tested in targeted mode, where C10 needs 17 steps.
- **Mostly single-file.** 1 of the 21 found flows crosses files.
- **Quarantined labels.** The OTel labels (P*, C*, A*, E*) come from evaluation services. Decision 0014 quarantines them, and they must not seed the evaluation set.
