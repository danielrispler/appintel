# Static-analysis experiments E1 and E2: kit, scorer and fixtures

The protocol is `docs/prototypes/static-analysis-e1-e2-protocol.md`, and it governs everything here. This is throwaway experiment code: Python 3.9, standard library only, no network except when fetching the corpus.

## Layout

| Path | What |
|---|---|
| `corpus.json` | The pinned corpus. Holds the commits, licences, splits, labelling scope and a content hash of the in-scope files |
| `kit/corpus.py` | Fetches the corpus at the pinned commits (codeload tarballs, links refused), checks the scope hash, and lists the scope |
| `kit/sample.py` | The seeded, stratified sample with stratified ranks, and the frozen shrink rule (`--shrink-rate`) |
| `kit/completion.py` | Completion records per family, file and class (explicit zeroes); their check against the labels; the ground-truth merge |
| `kit/schema.py`, `kit/match.py` | The label schema, keys, call-edge populations, decision-bearing attributes, pair identity, and one-to-one fact matching |
| `kit/validate.py` | Deterministic validation of every label against the corpus |
| `kit/agree.py` | Blind cross-check packets, agreement (unit, key and decision attributes), the audit roster, and adjudication bookkeeping |
| `kit/draw.py` | Seeded draw of E1 flows from `labelling/allocation.json`. It refuses conflicting proposals or inconsistent pairs, and writes the label-blind candidate lists |
| `kit/freeze.py` | The ground-truth manifest, per-experiment freezes, and the held-out release gate (run by the runner only) |
| `labelling/instructions/` | Instructions for the labellers, the cross-check and the adjudicator |
| `config/e1.json`, `config/e2.json` | The frozen decision tables, engine knobs and E2 combinations |
| `scorer/` | The E1, E2, HTTP-stitch and identity scorers; `decide.py` applies the decision tables |
| `scorer/tests/` | 76 fixtures with known answers, release-gate refusals included. From this directory, run `python3 -I -B -m unittest discover -s scorer/tests -t .` |

## Order of work

1. **Fetch the corpus:** `kit/corpus.py fetch --split tuning|held_out --dest $CORPUS`.
   - Labellers and the runner fetch both splits.
   - Arm builders work in a tuning-only workspace: tuning repositories only, no `$SA_GT_DIR`.
2. **Draw the sample:** `kit/sample.py --dest $CORPUS`.
3. **Timed tuning batch.**
   - Both families label ranks 1, 2 (edge-labelled) and 11, 12 (ordinary) of each tuning repository, one invocation per file, and the time is recorded.
   - Apply `kit/sample.py --shrink-edge-rate E --shrink-plain-rate O`, with the slower family's mean minutes for each kind.
   - If it says the floor does not fit, stop and ask the owner.
4. **Label and cross-check.**
   - Start each family's completion record with `kit/completion.py roster`.
   - Label from source, following `labelling/instructions/`.
   - Check with `kit/validate.py ...` and `kit/completion.py check ...`.
   - Agree with `kit/agree.py facts|packets|flows`.
   - Adjudicate everything in `to_adjudicate.jsonl` and `audit_roster.jsonl` in a separate Claude Code session.
   - Run `kit/agree.py finalize ...` and `kit/completion.py merge ...`.
5. **Draw and freeze the ground truth** in `$SA_GT_DIR`, which lies outside every worktree.
   - `kit/draw.py --accepted ... --gt-dir $SA_GT_DIR`. Resolve any refusal through adjudication.
   - Check the pairs with `stitch.pairs_off_roster`.
   - `kit/freeze.py gt --gt-dir $SA_GT_DIR`. Commit `ground-truth.manifest` and tag `sa-gt-freeze`.
6. **Build and tune each experiment's arms** on tuning code: `arms/<exp>/` and `methods/<exp>/`. C0 is tagged `sa-c0-pin` before J1 or O1 tuning starts.
   - `kit/freeze.py arms --exp <exp>`. Commit the record and tag `sa-<exp>-freeze`.
   - Codex reviews (R2) and the result is recorded in `freeze/<exp>-r2.json`.
7. **Release, by the runner only.** E2 first, then E1 with the pinned E2 edges:
   - `kit/freeze.py release --exp e2 --gt-dir $SA_GT_DIR --dest $HELDOUT --inputs $RUN`;
   - after E2's run, pin arm X's edge output with `kit/freeze.py pin-e2-edges --file <X edges>`;
   - for E1, add `--exp e1` and `--e2-edges <the same file>`.
8. **Run, score and decide** with `scorer/e1.py`, `scorer/e2.py` (manifest and completion required), `scorer/stitch.py`, `scorer/identity.py` and `scorer/decide.py`.

Raw outputs go under `raw/<arm>/<repo>/`, and scored outputs under `results/`.
