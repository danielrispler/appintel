-- Ticket #146. Decision records (verification.md section 5, threat model
-- section 3): every ingest of the decisions folder keeps each record's
-- content, after redaction, under its hash, as declaration items are kept
-- (migration 008). A record counts only while its file is found unchanged
-- and its hash is in trusted configuration; the stored content keeps what
-- an approved hash named after the file is edited or deleted.

CREATE TABLE decision_record (
    repository TEXT NOT NULL,
    record_hash TEXT NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY (repository, record_hash)
);
