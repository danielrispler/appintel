# E2 combination X

X parses JavaScript and TypeScript with Oxc, binds identifier references to declarations, and resolves modules before applying the seven E2 fact rules. Each repository runs in its own native process under the macOS Seatbelt profile. The process can read that repository, write its result directory, and has networking denied. Installed project dependencies are refused and project code is never loaded.

## Build, run and score

From `prototypes/static-analysis/` on macOS, with Rust 1.98 or newer (tested with 1.99.0). The build can fetch crates. The run takes a corpus directory, a **new** output directory and explicit repository names. The commands below use a fresh directory so they can be repeated alongside the saved results.

```sh
cargo build --release --locked --manifest-path arms/e2/x/Cargo.toml
TUNING=/Users/danielrispler/work/appintel-e12-tuning
RUN=$(mktemp -d)/X
arms/e2/x/run.sh "$TUNING/corpus" "$RUN" codu seanotes
python3 -I -B scorer/e2.py --gold "$TUNING/gt/facts.jsonl" --pred "$RUN/pred.jsonl" \
  --manifest "$RUN/manifest.jsonl" --completion "$TUNING/gt/completion.jsonl" \
  --sample-dir labelling/sample --repos codu,seanotes --out "$RUN/scores.json"
python3 -I -B arms/e2/x/tests/smoke.py
```

`pred.jsonl`, `manifest.jsonl` and `declarations.jsonl` are emitted per repository and pooled. The declaration stream retains distinct spans before identity grouping. Callable records include parameter spans, and edge attributes include argument spans for E1. The synthetic smoke test covers two mount prefixes, CommonJS, workspace and barrel imports, renamed defaults, dynamic imports, both ORMs, RTK Query, tRPC, shadowing, half-open Unicode columns and manifest failures.

## Dependencies

| Direct dependency | Pinned version | Licence | Use |
|---|---|---|---|
| oxc_parser, oxc_ast, oxc_semantic, oxc_span, oxc_allocator | 0.162.0 | MIT | Native parsing, ESTree representation, lexical bindings and source offsets |
| oxc_resolver | 11.25.0 | MIT | Module lookup, tsconfig paths, baseUrl, extension aliases and package exports |
| serde, serde_json | 1.0.230, 1.0.157 | MIT or Apache-2.0 | ESTree and JSONL |
| walkdir, globset | 2.5.1, 0.4.22 | Unlicense or MIT | Source traversal and workspace globs |
| regex, fancy-regex | 1.13.2, 0.18.0 | MIT or Apache-2.0 (regex), MIT (fancy-regex) | Prisma declarations, literal SQL table names and the kit's scope expressions |

The lockfile pins transitive versions. The Zod edge rule canonicalises its default namespace to its equivalent named export, as declared by the package. [Zod 4.6.7 entry point](https://unpkg.com/zod@4.6.7/index.js)

## Tuning results

The scorer pooled `codu` and `seanotes`. Counts below use its resolved predictions and eligible gold. Wilson intervals, per-repository results and type-dependent diagnostics are in the [scorer output](../../../results/e2-x-tuning.json).

| Class | Matched | Predicted | Gold | Unresolved predictions | Precision | Recall |
|---|---:|---:|---:|---:|---:|---:|
| Route handler | 9 | 9 | 9 | 0 | 1 | 1 |
| Server action | 2 | 2 | 2 | 0 | 1 | 1 |
| ORM site | 117 | 117 | 121 | 4 | 1 | 0.966942 |
| Environment key | 30 | 30 | 30 | 0 | 1 | 1 |
| Outbound call | 17 | 20 | 17 | 0 | 0.85 | 1 |
| Cross-file call edge | 56 | 56 | 60 | 196 | 1 | 0.933333 |
| Same-file call edge | 15 | 15 | 15 | 0 | 1 | 1 |
| External call edge | 145 | 145 | 145 | 0 | 1 | 1 |
| Import resolution | 175 | 175 | 175 | 0 | 1 | 1 |

All sampled files parsed, with zero contradictory predictions. Gold completion covered 60/60 applicable pairs per ordinary class and 20/20 per edge/import class. Two unresolved gold call edges were ineligible. All three unmatched outbound predictions are tRPC calls in an early-labelled codu file, consistent with the A2 caveat. Routes, actions and outbound calls each have fewer than 20 eligible tuning facts.

The identity scorer found 243 of 6,361 emitted definitions sharing a non-mergeable identity (3.82%). These definitions include local variables in distinct lexical blocks or callbacks sharing an enclosing qualified name. [Tuning identity report](../../../results/e2-x-identity-tuning.json)

Four relational Drizzle reads retain an unresolved table on a context-provided receiver. Other limits include dynamic mounts, complex workspace manifests, runtime dispatch, and unrecognised SDK or client factories. Value tracing has a 72-step budget, re-export walks have 128 steps, and mount paths have a 24-level bound. An unresolved key is available to the checker combinations.

Setup, implementation, tuning and scoring took about 18 minutes on 2026-12-10 (13:24–13:42 UTC). These are tuning measurements for ticket #76. Release, held-out accuracy and controlled cost measurement belong to the runner.
