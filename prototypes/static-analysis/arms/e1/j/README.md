# E1 Joern arms and K-stitch

For ticket #75. J0 and J1 use Joern v4.0.705, the pinned include-list launcher, one CPG per locked component, call depth 4 and a limit of 20 returned paths. J0 uses Joern's default semantics. J1 reads the shared transformation catalogue and adds receiver summaries. K-stitch runs J1 queries between positional argument and parameter anchors from E2 X.

## Build, run and score

From the repository root on macOS with the prepared E1 tools. Each run requires a new output directory. The build fetches one SHA-256-checked Joern source file on its first invocation. Only the build uses the network.

```sh
S=prototypes/static-analysis
J="$S/arms/e1/j"
T=/Users/danielrispler/work/appintel-e12-tuning
R=$(mktemp -d)
"$J/build.sh"
"$J/j0" "$T/corpus" "$T/candidates_tuning.jsonl" "$R/J0"
"$J/j1" "$T/corpus" "$T/candidates_tuning.jsonl" "$R/J1"
"$J/k-stitch" "$T/corpus" "$T/candidates_tuning.jsonl" "$R/K-stitch" --x "$S/raw/X"
python3 -IB "$J/score.py" "$T" "$R" "$R/archive"
```

Each arm writes scorer-ready `rows.jsonl`, per-repository rows and parse manifests, logs, cost measurements and scratch CPGs. The scorer driver verifies the supplied blind list against the seeded tuning draw and runs the repository scorer separately on each repository and the pool. Pass `"$S"` as its last argument to update the worktree archive. The analysis worker and all its subprocesses inherit Seatbelt with networking denied and writes restricted to the output directory. The parent samples process-group RSS every 100 ms.

## Queries and evidence

The frontend generated CPG records for all 551 listed files, comprising 381 Codu web files, six Codu lambdas and 164 SeaNotes web files. The query loads components on demand. It converts Babel's UTF-16 positions into the kit's half-open Unicode coordinates, selects an expression, parameter, positive-index call argument or assignment RHS representing a property value, and checks both endpoint identities on each returned path. Joern deduplicates paths internally. Counts describe paths its API exposes. A diagnostic observer records its existing depth and fan-out cuts. An unsuccessful bounded query returns `unknown:bound_hit`. The raw rows retain a bound flag when an anchored witness survives a cut.

J1 attaches native Joern summaries to individual resolved API sites. It checks catalogue arity and guards before specialising a site. The OSS validator treats any return mapping as enabling a return edge, so J1 also removes the reaching-definition edge from the specific catalogue input to the call result. The prefix guard checks primitive-string type evidence, zero start and a finite numeric literal bound. Unknown receiver types keep default semantics. The synthetic alias, arity, string/array, Web Crypto, Unicode and logger controls run with `python3 -IB "$J/test_semantics.py"`.

K-stitch searches the X graph breadth-first, joins unambiguous callable definitions and enumerates positional mappings inside each call chain. Rest arguments share the whole rest-parameter span. A zero-edge chain runs one local J1 query. Candidate confirmation requires a complete chain and the recorded paths concatenate its witnesses. The three-edge and 20-chain boundary fixtures run with `python3 -IB "$J/test_stitch.py"`. [Segment generator](../../../methods/e1/kstitch.py)

## Tuning scores

| Scope | Arm | Strict precision¹ | Positive recall | Cross-file recall | False confirmations / evaluable negatives | Evaluable |
|---|---|---:|---:|---:|---:|---:|
| Codu | J0 | 1/4 | 1/8 | 0/7 | 3/5 | 13/13 |
| Codu | J1 | 1/4 | 1/8 | 0/7 | 3/5 | 13/13 |
| Codu | K-stitch | 3/4 | 3/8 | 2/7 | 1/2 | 8/13 |
| SeaNotes | J0 | 1/4 | 1/4 | 1/4 | 1/3 | 6/9 |
| SeaNotes | J1 | 1/3 | 1/4 | 1/4 | 0/3 | 6/9 |
| SeaNotes | K-stitch | 2/5 | 2/4 | 2/4 | 1/4 | 8/9 |
| Pooled | J0 | 2/8 | 2/12 | 1/11 | 4/8 | 19/22 |
| Pooled | J1 | 2/7 | 2/12 | 1/11 | 3/8 | 19/22 |
| Pooled | K-stitch | 5/9 | 5/12 | 4/11 | 2/6 | 16/22 |

¹ Derived as credited positives divided by all confirmed candidates, including confirmations with invalid traces. E1 scores recall and FCR. The scorer JSON includes Wilson intervals and individual classifications. [Pooled](../../../results/tuning/j-tuning.json) · [Codu](../../../results/tuning/j-codu.json) · [SeaNotes](../../../results/tuning/j-seanotes.json)

| Arm | P2 recall | P4 recall | P6 recall | N1 FCR | N2 FCR | N3 FCR | N4 FCR | N5 FCR |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| J0 | 1/6 | 0/3 | 1/3 | 1/1 | 2/2 | 1/2 | 0/2 | 0/1 |
| J1 | 1/6 | 0/3 | 1/3 | 1/1 | 1/2 | 1/2 | 0/2 | 0/1 |
| K-stitch | 2/6 | 0/3 | 3/3 | 1/1 | 1/2 | 0/1 | 0/2 | 0/0 |

J1 removed the J0 false confirmation through bcrypt on E1-T-008. The remaining N2 false confirmation involves a provider-issued ID. K-stitch ran 40 segment queries and gained three strictly credited cross-file candidates over J1, E1-T-001, E1-T-005 and E1-T-017. It also confirmed a negative on E1-T-021. Five candidates lacked a unique enclosing X definition and one hit a J1 bound. All three arms confirmed two positives with invalid traces. [K-stitch plans](../../../raw/K-stitch/tuning-plans.jsonl) · [Segment witnesses](../../../raw/K-stitch/tuning-segments.jsonl)

## Cost, versions and limits

| Arm | Cold first answer, s | Next 10, s | Following 10, s | Peak process-group RSS, MiB |
|---|---:|---:|---:|---:|
| J0 | 17.099 | 0.759 | 0.159 | 1100.6 |
| J1 | 15.385 | 0.787 | 0.150 | 1195.8 |
| K-stitch | 14.343 | 0.742 | 0.307 | 1210.4 |

Each timing is one cold process run with fresh graphs, in supplied candidate order. Frontend building, loading, overlays and first query are included. Filesystem caches could be warm. The process sampler observed zero other monitored engine executables. Installed J runtime and build artifacts occupied 2389.4 MiB. K-stitch consumes X's existing output, so its figures exclude producing X. Per-component build and load times, RSS samples and query diagnostics are in the raw archives. [J0](../../../raw/J0/tuning-cost.json) · [J1](../../../raw/J1/tuning-cost.json) · [K-stitch](../../../raw/K-stitch/tuning-cost.json)

Joern and its frontend are Apache-2.0. The pinned astgen helper is 3.57.0, Apache-2.0. Temurin JDK 21.0.13.1+2 is GPL-2.0 with the Classpath Exception for designated files. The Joern distribution supplies the Scala 3.9.0 compiler (Apache-2.0), ujson 4.4.3 (MIT), FlatGraph 0.1.36 and Log4j 2.20.0 (Apache-2.0) for compiled queries, graph updates and diagnostics. The driver and scorer use system Python 3.9.6 and its standard library (PSF). [Pinned launcher and helper licence inventory](../PRERUN.md) · [Joern task expansion](https://github.com/joernio/joern/blob/v4.0.705/dataflowengineoss/src/main/scala/io/joern/dataflowengineoss/queryengine/TaskCreator.scala) · [Scala](https://github.com/scala/scala3/blob/main/LICENSE) · [ujson](https://github.com/com-lihaoyi/upickle/blob/main/LICENSE) · [FlatGraph](https://github.com/joernio/flatgraph/blob/master/LICENSE)

The supplied tuning pool has 12 positives and 10 negatives. Section 4.5 allocates eight tuning negatives. This worker used all 22 supplied candidates and the requested Codex session. Noisy type recovery, unrepresented functions in X, missing required crossings and Joern's 4,000-definition skip on one Codu module limit the interpretation. The shared catalogue has no whole-response rule for the provider lookup. Held-out selection and R2 remain with the coordinator.

Total builder wall time was approximately 19 minutes on 2026-12-10, from 13:45 to 14:04 UTC, including setup, both arms, K-stitch, tuning runs, scoring and verification. This is below the one-working-day tuning allowance.
