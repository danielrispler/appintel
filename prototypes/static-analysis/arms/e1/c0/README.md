# E1 C0 control

C0 uses Oxc's parser, semantic symbol IDs and reference flags. It processes declarators and assignment writes in source order within the source's enclosing function. A nested function has its own analysis boundary. Destructuring seeds the declared bindings, reassignment kills a binding, and a function call on a tracked argument can propagate it. A confirmation emits exactly the two endpoint starts. C0 has no transformation catalogue or tuning knobs.

## Reproduce from the repository root

```sh
C0=prototypes/static-analysis/arms/e1/c0
T=/Users/danielrispler/work/appintel-e12-tuning
cargo test --locked --manifest-path "$C0/Cargo.toml"
cargo build --release --locked --manifest-path "$C0/Cargo.toml"
python3 -IB "$C0/tuning.py" "$T"
```

For an existing blind list, the single analysis command is:

```sh
"$C0/run.sh" "$T/corpus" "$T/candidates_tuning.jsonl" > "$T/c0.jsonl"
```

The launcher requires macOS Seatbelt. The arm reads candidates on stdin and emits scorer rows on stdout, with parse observations on stderr. Different files or enclosing functions give a direct rejection. Invalid coordinates or a missing same-file input give `unknown:missing_anchor`. Parser, semantic or I/O failures give `unknown:error`.

The tuning driver applies `kit.draw.candidates_for` with the allocation seed to all supplied rows. It saves the blind list, an ID-aligned scoring copy, raw rows and per-repository scope manifests in the tuning workspace, and invokes `scorer/e1.py` for the pool and each repository. The arm receives only the blind input. The 22 supplied rows are single-family labels (8 validated, 14 unreviewed) with 12 positives and 10 negatives. Section 4.5 specifies 12 and 8. Results describe the supplied pool.

## Tuning scores

| Population | Credited / positives (recall) | False confirmations / evaluable negatives (FCR) | Misses | Correct rejections | Unknown |
|---|---:|---:|---:|---:|---:|
| Codu | 1/8 (12.5%) | 1/5 (20%) | 7 | 4 | 0 |
| SeaNotes | 0/4 (0%) | 1/5 (20%) | 4 | 4 | 0 |
| Pooled | 1/12 (8.33%) | 2/10 (20%) | 11 | 8 | 0 |
| Intra-function | 1/1 (100%) | 2/8 (25%) | 0 | 6 | 0 |

Cross-file recall was 0/11. Positive recall by stratum was P2 0/6, P4 0/3 and P6 1/3. False confirmations by negative stratum were N1 0/2, N2 2/2, N3 0/2, N4 0/2 and N5 0/2. Evaluable share was 22/22. Confirmation precision on this pool, derived from the counts, was 1/3. The E1 scorer reports recall and FCR and gives Wilson intervals in its JSON. [Pooled score](../../../results/tuning/c0-tuning.json) · [Codu](../../../results/tuning/c0-codu.json) · [SeaNotes](../../../results/tuning/c0-seanotes.json)

## Versions and timing

Oxc allocator, AST, parser, semantic and spans are pinned to 0.162.0 (MIT). Serde 1.0.230 and serde_json 1.0.157 are MIT OR Apache-2.0. Cargo.lock pins transitive dependencies. Built with rustc 1.99.0 on macOS arm64. Python's standard library drives the existing draw and scorer. C0 tuning time was zero. The first successful scoring run finished at approximately 13:33 UTC on 2026-12-10. [Oxc semantic](https://docs.rs/oxc_semantic/0.162.0/oxc_semantic/) · [Serde](https://github.com/serde-rs/serde) · [serde_json](https://github.com/serde-rs/json)
