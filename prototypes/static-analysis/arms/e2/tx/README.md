# E2 combination TX

TX takes ORM sites and all call edges from tree-sitter (T). Oxc (X) supplies route handlers, server actions, environment keys, outbound calls and imports. This recovered all 121 labelled ORM sites and 57/60 cross-file calls on tuning. [Pooled and per-repository scores with Wilson intervals](../../../results/e2-tx-tuning.json)

## Source selection

The rule, stated before applying it, maximises pooled tuning F1 for each of the seven classes, using `2 × matched / (resolved predictions + eligible gold)`. A tie goes to the component with fewer unresolved tuning predictions in the scored population, then to X. The call-edge comparison uses the protocol's gated cross-file population. Its same-file and external diagnostics inherit that source. In particular, all eight external-edge disagreements from T carry through to TX. [Fixed mapping](../../../config/e2.json)

Each class's records are copied whole from one component. TX reports the status of each contributing parser in its per-file manifest. A file is parsed when either component parsed it, otherwise a parse error takes precedence over exclusion. This preserves valid facts where a single parser failed. Both parsed all 60 sampled files. T failed on two other files where X succeeded. X supplies the raw declaration stream for identity scoring, preserving individual spans. [Deterministic merge](../../../methods/e2/merge.py)

## Reproduce on macOS

Start in `prototypes/static-analysis/`. The commands were tested with Rust 1.99.0 and Python 3.9.6. Both native components run in their own read-only, network-denied Seatbelt process. The isolated merge reads their results. Use a fresh output directory.

```sh
tuning=/Users/danielrispler/work/appintel-e12-tuning
out=$(mktemp -d)/TX
cargo build --release --locked --manifest-path arms/e2/x/Cargo.toml
cargo build --release --locked --manifest-path arms/e2/t/Cargo.toml
python3 -I -B methods/e2/run_combination.py TX "$tuning/corpus" "$out" codu seanotes
python3 -I -B scorer/e2.py --gold "$tuning/gt/facts.jsonl" --completion "$tuning/gt/completion.jsonl" \
  --sample-dir labelling/sample --repos codu,seanotes --pred "$out/pred.jsonl" \
  --manifest "$out/manifest.jsonl" --out "$out/scores.json"
```

The native arms use Oxc 0.162.0, oxc_resolver 11.25.0, tree-sitter 0.27.2 and tree-sitter-typescript 0.23.2 (all MIT). The merge uses the Python standard library (PSF licence). Both component lockfiles pin the remaining dependencies. [X dependencies and licences](../x/README.md#dependencies) · [T dependencies and licences](../t/README.md#pinned-dependencies)

## Tuning measurements

| Class | Source | Matched | Resolved predictions | Eligible gold | Unresolved predictions | Precision | Recall |
|---|---|---:|---:|---:|---:|---:|---:|
| Route handler | X | 9 | 9 | 9 | 0 | 1 | 1 |
| Server action | X | 2 | 2 | 2 | 0 | 1 | 1 |
| ORM site | T | 121 | 121 | 121 | 0 | 1 | 1 |
| Environment key | X | 30 | 30 | 30 | 0 | 1 | 1 |
| Outbound call | X | 17 | 20 | 17 | 0 | 0.85 | 1 |
| Cross-file call edge | T | 57 | 57 | 60 | 62 | 1 | 0.95 |
| Same-file call edge | T | 15 | 15 | 15 | 0 | 1 | 1 |
| External call edge | T | 137 | 145 | 145 | 0 | 0.944828 | 0.944828 |
| Import resolution | X | 175 | 175 | 175 | 0 | 1 | 1 |

The two-checkout run took 1.317 s including X, T, merge and pooling. All 340 applicable tuning file/class pairs were complete, with zero contradictory predictions. Route handlers, server actions and outbound calls each had fewer than 20 eligible facts. Amendment A2 records that some earlier outbound labels may omit tRPC calls. Combined TX and X+C6 development, tuning, scoring and verification took about 11 minutes on 2026-12-10. [Timing record](../../../raw/TX/run.json)
