# E2 combination X+C6

On the two tuning checkouts, TypeScript recovered three cross-file calls through an abstract receiver, raising X's recall from 56/60 to 59/60 at precision 59/59. The other class scores equalled X's. [Pooled and per-repository scorer output, including Wilson intervals](../../../results/e2-x+c6-tuning.json)

## Reproduce on macOS

Start in `prototypes/static-analysis/`. Use Rust 1.98 or newer (tested with 1.99.0), Python 3.9+ and Node 22.23.1. The native and checker processes run under Seatbelt with networking denied and the checkout read-only. The npm install is a separate build step. The run requires a fresh output directory.

```sh
tuning=/Users/danielrispler/work/appintel-e12-tuning
ts6=/Users/danielrispler/work/appintel-e12-tools/ts6
out=$(mktemp -d)/X+C6
cargo build --release --locked --manifest-path arms/e2/x/Cargo.toml
npm install --prefix "$ts6" --save-exact --ignore-scripts --no-audit --no-fund typescript@6.0.3
python3 -I -B methods/e2/run_combination.py X+C6 "$tuning/corpus" "$out" codu seanotes --ts6 "$ts6"
python3 -I -B scorer/e2.py --gold "$tuning/gt/facts.jsonl" --completion "$tuning/gt/completion.jsonl" \
  --sample-dir labelling/sample --repos codu,seanotes --pred "$out/pred.jsonl" \
  --manifest "$out/manifest.jsonl" --out "$out/scores.json"
python3 -I -B methods/e2/tests/combination.py "$ts6"
```

TypeScript **6.0.3** (Apache-2.0) supplies the compiler, default libraries, symbol bindings and resolved signatures. Node **22.23.1** (MIT, with bundled third-party notices) hosts it. X supplies the native parser, semantic index and resolver. Python 3.9.6 (PSF licence) runs the merge and scorer using its standard library. [X dependencies and licences](../x/README.md#dependencies) · [Pinned compiler package](https://registry.npmjs.org/typescript/-/typescript-6.0.3.tgz)

## Checker and merge contract

For each checkout, the host inventories regular files, rejects `node_modules`, and groups queried files by nearest `tsconfig.json`. It loads the config, its included files and the queried roots. Files without a config share an inferred project. Compiler reads are confined to the checkout inventory and the compiler's standard libraries. The compiler does no emit and loads no project plugins or executable config.

The host receives one JSON object on stdin with `parsed` (X's parsed repository-relative paths) and `queries` (in X row order, then key-field order). Each query contains `unit`, `class`, `key` and `field`. The checker matches the exact half-open callee or binding span, converting Unicode code-point columns to TypeScript offsets. For a nonempty batch the host writes a timing marker, `first\n`, at the first answer. The final JSON contains `values`, one string or null per query, in order, plus timings. This is the replacement point for another checker. [C6 host](../../../methods/e2/c6/host.cjs) · [Field queries](../../../methods/e2/c6/query.cjs)

The checker queries concrete call signatures, local import declarations, literal environment-key types, client annotations or constructors, and Drizzle schema properties bound to table factories. An abstract receiver gives a call target only when the known concrete subclasses converge on one implementation body. Missing external types, multiple implementations, and signatures without a reachable body can leave a field unresolved.

The merge consumes the ordered values independently of the checker. It copies each X row, replaces only unresolved key fields, and keeps the first occurrence of each exact repository, class, span and resulting key. X's manifest and raw declarations pass through. The `fills.jsonl` file in each repository directory records every replacement. As required by field-only replacement, an edge can retain X's `attrs.edge_scope: "unresolved"` after its target is filled. The scorer derives the population from the key. [Merge implementation](../../../methods/e2/merge.py)

## Tuning measurements

| Class | Matched | Resolved predictions | Eligible gold | Unresolved predictions | Precision | Recall |
|---|---:|---:|---:|---:|---:|---:|
| Route handler | 9 | 9 | 9 | 0 | 1 | 1 |
| Server action | 2 | 2 | 2 | 0 | 1 | 1 |
| ORM site | 117 | 117 | 121 | 4 | 1 | 0.966942 |
| Environment key | 30 | 30 | 30 | 0 | 1 | 1 |
| Outbound call | 17 | 20 | 17 | 0 | 0.85 | 1 |
| Cross-file call edge | 59 | 59 | 60 | 193 | 1 | 0.983333 |
| Same-file call edge | 15 | 15 | 15 | 0 | 1 | 1 |
| External call edge | 145 | 145 | 145 | 0 | 1 | 1 |
| Import resolution | 175 | 175 | 175 | 0 | 1 | 1 |

| Checkout | Fields queried | Filled | Left unresolved | Scored fills matched / scored | Cold first answer | Checker total | Whole combination |
|---|---:|---:|---:|---:|---:|---:|---:|
| codu | 4,162 | 28 | 4,134 | 0/0 | 0.509 s | 0.994 s | 1.446 s |
| seanotes | 591 | 14 | 577 | 3/3 | 0.390 s | 0.507 s | 0.703 s |

Across 13,399 X predictions, C6 filled 42 fields and left 4,711 unresolved. The fills comprised 28 ORM table names, 12 edge targets and two SDK packages. There were zero duplicate collapses and zero wrong answers among the three scored fills. The remaining 39 have no eligible tuning labels. Four sampled Drizzle model names on context-provided receivers remain unresolved. All 60 sampled files parsed, with zero contradictory predictions. The tuning labels use the single-family procedure in amendment A1.

Cold first answer runs from launching the sandboxed checker to receiving its first reply. The two checker processes took 1.500 s in total. The complete run including native X, both checker starts, merge and pooling took 2.150 s. These are single tuning runs. The runner owns the controlled cost and peak-RSS measurements. Combined X+C6 and TX development, tuning, scoring and verification took about 11 minutes on 2026-12-10. [Timing record](../../../raw/X+C6/run.json)
