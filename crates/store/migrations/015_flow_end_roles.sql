-- #182 (spec #170): a confirmed flow's evidence records its source and sink
-- as structured roles, `source` and `sink`, beside `supports` for the steps
-- between. SQLite cannot change a CHECK constraint, so the table is rebuilt
-- with its rows; a stored run keeps its roles as they were.

CREATE TABLE evidence_with_flow_roles (
    run_id TEXT NOT NULL,
    claim_no INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('static_observation','runtime_observation','user_declaration','documented','ai_inference')),
    role TEXT NOT NULL CHECK (role IN ('supports','opposes','source','sink')),
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    locator TEXT NOT NULL,
    PRIMARY KEY (run_id, claim_no, ordinal),
    FOREIGN KEY (run_id, claim_no) REFERENCES claim (run_id, claim_no),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot)
);

INSERT INTO evidence_with_flow_roles
    (run_id, claim_no, ordinal, origin, role, repository, snapshot, locator)
SELECT run_id, claim_no, ordinal, origin, role, repository, snapshot, locator
FROM evidence;

DROP TABLE evidence;
ALTER TABLE evidence_with_flow_roles RENAME TO evidence;
