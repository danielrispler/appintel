-- Ticket #118. The input versions computed for, or selected by, each snapshot's
-- basis (docs/knowledge/model.md section 6), such as the engine input set an
-- analysis computed for that snapshot. A claim is visible in a basis only when
-- each input version in its dependency set is one of these. They are kept per
-- snapshot, not per run: there is no latest-run rule (model section 7).

CREATE TABLE basis_input (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    kind TEXT NOT NULL,
    input_key TEXT NOT NULL,
    input_version TEXT NOT NULL,
    PRIMARY KEY (repository, snapshot, kind, input_key, input_version),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot)
);
