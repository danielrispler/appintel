# Structural extraction: Graphify versus direct tree-sitter (throwaway)

Ticket #42. Results and conclusions: `docs/research/technical/graphify-versus-direct-tree-sitter.md`. This folder only holds the scripts and raw outputs.

Nothing here executes code from the analysed repositories. They are only parsed. Graphify runs only with `--code-only`, `GRAPHIFY_BACKEND=none` and the API-key variables unset.

| File | What it does |
|---|---|
| `sample.py`, `sample.json` | Deterministic file sample (rule in the docstring). `sample_holdout.json` is the held-out set |
| `direct_extract.py` | The direct route: tree-sitter queries for definitions, imports and calls in TypeScript, Go and Python, plus a simple name and import resolver. Stands in for the Rust `tree-sitter` crate (same grammars, same query language) |
| `graphify_facts.py` | Projects an existing Graphify `graph.json` onto the same three fact types |
| `compare.py` | Normalises both outputs to tool-neutral keys, dumps a union for hand-checking, or scores both against `reference.json` |
| `show_union.py`, `disagreements.py` | Print a file's union of facts or the held-out disagreements, for the hand check |
| `reference.json` | The hand-checked reference for the 26 sample files (rules in its `_doc` field) |
| `identity_check.py` | Two Graphify runs and one small edit (line shift, rename, file move) compared on node IDs; same for the direct route |
| `location_stats.py` | Call sites versus (caller, target) edges, and lines holding more than one call |
| `results/` | `results-v1-first-pass.txt` (direct route as first written), `results-v2-after-fixes.txt` (after one round of three generic fixes), `holdout-adjudication.txt`, `location-stats.txt` |

Run (Python with `tree-sitter` 0.25 and the grammar wheels; the Graphify venv from `prototypes/storage-bench/.tools/gvenv` was used):

```
python -I compare.py <real-src> <graphify-out> sample.json score reference.json diff
python -I compare.py <real-src> <graphify-out> sample_holdout.json dump union_h.json
python -I disagreements.py union_h.json
```

`<real-src>` and `<graphify-out>` are `prototypes/storage-bench/data/real-src` and `.../data/graphify-out` (not committed).

## Correction (2026-12-10, decision 0014)

The review found limits in this measurement. The details are in the research document's "Correction" section, and TypeScript extraction is re-measured in "E2: TypeScript extraction substrate" (#76).

- **Held-out precision.** The direct route's held-out call precision was below Graphify's: TypeScript 0.93 against 1.00, and Go 0.95 / 0.86 (precision / recall) against 1.00 / 0.88. The research document's headline omits this.
- **Go name-uniqueness heuristic.** Go recall relied on it, and it failed on the held-out set: `ctx.Done()` was resolved to `scramClient.Done`.
- **External targets.** `compare.py` drops calls to external targets from scoring.
- **Reference seeding.** `reference.json` was seeded from the union of both tools' output.
- **Identity uniqueness.** `identity_check.py:58` computes duplicates on a set, so the count is always 0 and uniqueness was never tested.
- **Module resolution.** `direct_extract.py` resolves no tsconfig `paths` aliases or re-exports, and none were measured, while saas-starter imports through `@/`.
