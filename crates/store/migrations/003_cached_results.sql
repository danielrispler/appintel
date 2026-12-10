-- Ticket #106. Results a second run can reuse instead of recomputing, each kept
-- under the fingerprint of everything it read (decision 0005 section 6 and
-- docs/knowledge/model.md section 7): the extractor's output for a snapshot,
-- and the Opengrep answers and coverage for one engine input set. These are
-- not knowledge and have no standing; runs still store their own claims.
-- A new table rather than an edit to 001 or 002, which are applied already.

CREATE TABLE cached_result (
    repository TEXT NOT NULL,
    input_fingerprint TEXT NOT NULL,
    result TEXT NOT NULL,
    PRIMARY KEY (repository, input_fingerprint)
);
