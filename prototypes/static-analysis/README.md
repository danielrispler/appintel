# Static-analysis experiments E1 and E2: kit, scorer and fixtures

The protocol is `docs/prototypes/static-analysis-e1-e2-protocol.md`, and it governs everything here. This is throwaway experiment code: Python 3.9, standard library only, no network except when fetching the corpus.

## Layout

| Path | What |
|---|---|
| `corpus.json` | The pinned corpus. Holds the commits, licences, splits, labelling scope and a content hash of the in-scope files |
| `kit/corpus.py` | Fetches the corpus at the pinned commits (codeload tarballs, links refused), checks the scope hash, and lists the scope |
| `kit/sample.py` | The seeded, stratified sample of production files for E2 labelling |
| `kit/schema.py`, `kit/match.py` | The label schema, the per-class fact keys, and one-to-one fact matching |
| `kit/validate.py` | Deterministic validation of every label against the corpus |
| `kit/agree.py` | Blind cross-check packets, agreement between the two families, and adjudication bookkeeping |
| `kit/draw.py` | Seeded draw of E1 flows from `labelling/allocation.json`, and the label-blind candidate lists |
| `kit/freeze.py` | The ground-truth manifest, the code freeze, and the held-out release gate |
| `labelling/instructions/` | Instructions for the labellers, the cross-check and the adjudicator |
| `config/e1.json`, `config/e2.json` | The frozen decision tables, engine knobs and E2 combinations |
| `scorer/` | The E1, E2, HTTP-stitch and identity scorers; `decide.py` applies the decision tables |
| `scorer/tests/` | The R2 fixtures, with known answers. Run them with `python3 -I -m unittest discover -s scorer/tests -t .` from this directory |

## Order of work

1. **Fetch the corpus:** `kit/corpus.py fetch --split tuning|held_out --dest $CORPUS`.
   - Labellers fetch both splits.
   - Arm builders fetch only `tuning`, and get held-out code only through step 6.
2. **Draw the sample:** `kit/sample.py --dest $CORPUS`.
3. **Label and cross-check.**
   - Codex and Antigravity each label from source, following `labelling/instructions/`.
   - Check the labels: `kit/validate.py --dest $CORPUS --sample-dir labelling/sample <labels>`.
   - Agree: `kit/agree.py facts|packets|flows`.
   - Adjudicate in a separate Claude Code session, then run `kit/agree.py finalize`.
4. **Draw the flows into `$SA_GT_DIR`**, which lies outside every worktree:
   `kit/draw.py --accepted ... --gt-dir $SA_GT_DIR`.
   Then run `kit/freeze.py gt --gt-dir $SA_GT_DIR`, commit `ground-truth.manifest` and tag `sa-gt-freeze`.
5. **Build and tune the arms** on the tuning repositories only. Then run `kit/freeze.py arms`, commit `freeze/arms-freeze.json` and tag `sa-arms-freeze`.
6. **Release the held-out inputs:** `kit/freeze.py release --gt-dir $SA_GT_DIR --dest $HELDOUT --inputs $RUN`.
   It refuses if the frozen code changed, if the scorer fixtures fail, or if the ground truth no longer matches its manifest.
7. **Run, score and decide** with `scorer/e1.py`, `scorer/e2.py`, `scorer/stitch.py`, `scorer/identity.py` and `scorer/decide.py`.

Arm code goes under `arms/` and the frozen label-blind methods (segment generator, HTTP matcher, E2 merge) under `methods/`, both written in step 5. Raw outputs go under `raw/<arm>/<repo>/`, and scored outputs under `results/`.
