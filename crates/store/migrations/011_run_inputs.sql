-- Finding 3 of the M3 Codex review (#111). The input versions each run was
-- computed with. The snapshot's basis inputs (migration 004) hold the ones
-- computed last, so another run of the same snapshot, under another analysis
-- scope, may replace them before this run is evaluated; an evaluation of a
-- run uses the run's own. A run recorded before this migration has none, and
-- its evaluation reads the snapshot's basis inputs.

CREATE TABLE run_input (
    run_id TEXT NOT NULL REFERENCES analysis_run (run_id),
    kind TEXT NOT NULL,
    input_key TEXT NOT NULL,
    input_version TEXT NOT NULL,
    PRIMARY KEY (run_id, kind, input_key, input_version)
);
