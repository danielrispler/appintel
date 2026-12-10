-- Ticket #121. An extractor's coverage carries its declared support level per
-- capability, and the named gaps of a partial level (decision 0010,
-- docs/architecture/extractors-and-language-coverage.md section 1). Runs
-- recorded before this migration have no rows here.

CREATE TABLE coverage_support (
    run_id TEXT NOT NULL,
    component TEXT NOT NULL,
    capability TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('supported','partial','unsupported')),
    PRIMARY KEY (run_id, component, capability),
    FOREIGN KEY (run_id, component) REFERENCES coverage (run_id, component)
);

CREATE TABLE coverage_support_gap (
    run_id TEXT NOT NULL,
    component TEXT NOT NULL,
    capability TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    gap TEXT NOT NULL,
    PRIMARY KEY (run_id, component, capability, ordinal),
    FOREIGN KEY (run_id, component, capability)
        REFERENCES coverage_support (run_id, component, capability)
);
