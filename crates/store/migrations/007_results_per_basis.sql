-- Ticket #142. Requirement results kept per basis (docs/knowledge/model.md
-- section 6, verification.md section 7): the snapshot, its analysis inputs,
-- the approved context and decision hashes, the pack version, the catalogue
-- hash and the catalogue entries stale on the evaluation date. A basis is
-- identified by the hash of its canonical JSON, kept beside it. Results are
-- re-evaluated only when the basis changes. Each requirement's result
-- objects are kept as JSON, as the export carries them.

CREATE TABLE evaluation_basis (
    repository TEXT NOT NULL,
    basis_id TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    basis TEXT NOT NULL,
    PRIMARY KEY (repository, basis_id),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot)
);

CREATE TABLE requirement_result (
    repository TEXT NOT NULL,
    basis_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    requirement TEXT NOT NULL,
    result TEXT NOT NULL,
    PRIMARY KEY (repository, basis_id, ordinal),
    UNIQUE (repository, basis_id, requirement),
    FOREIGN KEY (repository, basis_id) REFERENCES evaluation_basis (repository, basis_id)
);
