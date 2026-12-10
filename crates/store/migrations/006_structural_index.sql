-- Ticket #127. The structural index (docs/knowledge/model.md section 5): the
-- extractor's definitions, imports and calls, after the redaction pass. It is
-- not knowledge: no claim, standing or evidence refers to it, and the export
-- never reads it. M2 keys it per snapshot, not per unit version
-- (docs/architecture/cargo-workspace.md); the manifest reference keeps it only
-- as long as its snapshot's manifest.

CREATE TABLE index_entry (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    entry TEXT NOT NULL CHECK (entry IN ('definition','import','call')),
    path TEXT NOT NULL,
    -- A definition's symbol path; an import's or call's enclosing function,
    -- NULL at module level.
    symbol TEXT,
    -- A definition's kind, such as function or class.
    definition_kind TEXT,
    -- An import's or call's target key, as the extractor names it.
    target TEXT,
    locator TEXT NOT NULL,
    PRIMARY KEY (repository, snapshot, ordinal),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot),
    CHECK (entry <> 'definition'
        OR (symbol IS NOT NULL AND definition_kind IS NOT NULL AND target IS NULL)),
    CHECK (entry = 'definition' OR (target IS NOT NULL AND definition_kind IS NULL))
);

CREATE INDEX index_entry_by_symbol ON index_entry (repository, snapshot, entry, symbol);
CREATE INDEX index_entry_by_target ON index_entry (repository, snapshot, entry, target);
CREATE INDEX index_entry_by_path ON index_entry (repository, snapshot, path);
