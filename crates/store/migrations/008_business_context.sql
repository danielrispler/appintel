-- Ticket #145. Business-context versions (business-context.md section 5):
-- every ingest of the declarations file keeps each declaration item's
-- content, after redaction, under its item hash, and the version's list of
-- item hashes under the version hash, so an approved version stays
-- recoverable after its file is edited. Results record the declaration
-- claims of the context version their basis evaluated.

CREATE TABLE declaration_item (
    repository TEXT NOT NULL,
    item_hash TEXT NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY (repository, item_hash)
);

CREATE TABLE context_version (
    repository TEXT NOT NULL,
    version_hash TEXT NOT NULL,
    items TEXT NOT NULL,
    PRIMARY KEY (repository, version_hash)
);

ALTER TABLE evaluation_basis ADD COLUMN declarations TEXT NOT NULL DEFAULT '[]';
