-- Ticket #105. A run also records what it could not establish and what each
-- component examined: an unconfirmed candidate flow is an open question, never
-- a claim with standing unknown (decision 0002 rule 7), and coverage is part of
-- every result and of the export (decision 0006 as amended by 0014).

CREATE TABLE coverage (
    run_id TEXT NOT NULL REFERENCES analysis_run (run_id),
    component TEXT NOT NULL,
    status TEXT NOT NULL,
    detail TEXT NOT NULL,
    PRIMARY KEY (run_id, component)
);

CREATE TABLE coverage_unit (
    run_id TEXT NOT NULL,
    component TEXT NOT NULL,
    status TEXT NOT NULL,
    unit_path TEXT NOT NULL,
    PRIMARY KEY (run_id, component, status, unit_path),
    FOREIGN KEY (run_id, component) REFERENCES coverage (run_id, component)
);

CREATE TABLE coverage_count (
    run_id TEXT NOT NULL,
    component TEXT NOT NULL,
    name TEXT NOT NULL,
    value INTEGER NOT NULL,
    PRIMARY KEY (run_id, component, name),
    FOREIGN KEY (run_id, component) REFERENCES coverage (run_id, component)
);

-- Keyed as decision 0005 section 4 keys open questions: (claim type asked,
-- subject key, scope).
CREATE TABLE open_question (
    run_id TEXT NOT NULL,
    claim_type TEXT NOT NULL,
    subject TEXT NOT NULL,
    scope TEXT NOT NULL,
    reason TEXT NOT NULL,
    PRIMARY KEY (run_id, claim_type, subject, scope),
    FOREIGN KEY (run_id, subject) REFERENCES entity (run_id, natural_key)
);
