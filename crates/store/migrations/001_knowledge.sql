CREATE TABLE manifest (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    base_snapshot TEXT,
    PRIMARY KEY (repository, snapshot),
    FOREIGN KEY (repository, base_snapshot) REFERENCES manifest (repository, snapshot),
    CHECK (snapshot <> base_snapshot)
);

CREATE TABLE unit_version (
    repository TEXT NOT NULL,
    unit_path TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    PRIMARY KEY (repository, unit_path, content_hash)
);

-- NULL content_hash is a deletion relative to the first parent.
CREATE TABLE manifest_entry (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    unit_path TEXT NOT NULL,
    content_hash TEXT,
    PRIMARY KEY (repository, snapshot, unit_path),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot),
    FOREIGN KEY (repository, unit_path, content_hash)
        REFERENCES unit_version (repository, unit_path, content_hash)
);

CREATE TABLE analysis_run (
    run_id TEXT NOT NULL PRIMARY KEY,
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    started_at TEXT NOT NULL,
    analyser_fingerprint TEXT NOT NULL,
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot)
);

CREATE TABLE entity (
    run_id TEXT NOT NULL REFERENCES analysis_run (run_id),
    natural_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    PRIMARY KEY (run_id, natural_key)
);

-- claim_no addresses one occurrence inside an immutable run. The UNIQUE
-- constraints enforce the typed natural key for each of its two target forms.
CREATE TABLE claim (
    run_id TEXT NOT NULL REFERENCES analysis_run (run_id),
    claim_no INTEGER NOT NULL,
    subject TEXT NOT NULL,
    predicate TEXT NOT NULL,
    object_key TEXT,
    literal_value TEXT,
    scope TEXT NOT NULL,
    standing TEXT NOT NULL CHECK (standing IN ('proposed','supported','verified','contradicted','withdrawn')),
    confidence TEXT NOT NULL CHECK (confidence IN ('low','medium','high')),
    CHECK ((object_key IS NULL) <> (literal_value IS NULL)),
    PRIMARY KEY (run_id, claim_no),
    UNIQUE (run_id, subject, predicate, object_key, scope),
    UNIQUE (run_id, subject, predicate, literal_value, scope),
    FOREIGN KEY (run_id, subject) REFERENCES entity (run_id, natural_key),
    FOREIGN KEY (run_id, object_key) REFERENCES entity (run_id, natural_key)
);

CREATE TABLE claim_unit (
    run_id TEXT NOT NULL,
    claim_no INTEGER NOT NULL,
    repository TEXT NOT NULL,
    unit_path TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    PRIMARY KEY (run_id, claim_no, repository, unit_path, content_hash),
    FOREIGN KEY (run_id, claim_no) REFERENCES claim (run_id, claim_no),
    FOREIGN KEY (repository, unit_path, content_hash) REFERENCES unit_version (repository, unit_path, content_hash)
);

CREATE TABLE claim_input (
    run_id TEXT NOT NULL,
    claim_no INTEGER NOT NULL,
    kind TEXT NOT NULL,
    input_key TEXT NOT NULL,
    input_version TEXT NOT NULL,
    PRIMARY KEY (run_id, claim_no, kind, input_key, input_version),
    FOREIGN KEY (run_id, claim_no) REFERENCES claim (run_id, claim_no)
);

CREATE TABLE evidence (
    run_id TEXT NOT NULL,
    claim_no INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('static_observation','runtime_observation','user_declaration','documented','ai_inference')),
    role TEXT NOT NULL CHECK (role IN ('supports','opposes')),
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    locator TEXT NOT NULL,
    PRIMARY KEY (run_id, claim_no, ordinal),
    FOREIGN KEY (run_id, claim_no) REFERENCES claim (run_id, claim_no),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot)
);

CREATE TABLE verification_record (
    run_id TEXT NOT NULL,
    claim_no INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    criterion TEXT NOT NULL,
    criterion_version TEXT NOT NULL,
    method TEXT NOT NULL,
    result TEXT NOT NULL,
    established TEXT NOT NULL,
    PRIMARY KEY (run_id, claim_no, ordinal),
    FOREIGN KEY (run_id, claim_no) REFERENCES claim (run_id, claim_no)
);
