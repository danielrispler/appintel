-- Finding 4 of the M3 Codex review, round 2 (#111). The structural index
-- (migration 006) was kept per snapshot, so a run of the snapshot under
-- another analysis scope replaced it, and an evaluation of a scoped run read
-- the call edges of files outside its scope. It is now kept per snapshot and
-- extractor input set (the extraction cache key, which holds the scope), and
-- an evaluation reads the one of its run's inputs. Existing rows take the
-- input set their snapshot's basis holds, the one recorded last, as they were
-- written last.

CREATE TABLE index_entry_by_input_set (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    input_set TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    entry TEXT NOT NULL CHECK (entry IN ('definition','import','call')),
    path TEXT NOT NULL,
    symbol TEXT,
    definition_kind TEXT,
    target TEXT,
    locator TEXT NOT NULL,
    PRIMARY KEY (repository, snapshot, input_set, ordinal),
    FOREIGN KEY (repository, snapshot) REFERENCES manifest (repository, snapshot),
    CHECK (entry <> 'definition'
        OR (symbol IS NOT NULL AND definition_kind IS NOT NULL AND target IS NULL)),
    CHECK (entry = 'definition' OR (target IS NOT NULL AND definition_kind IS NULL))
);

INSERT INTO index_entry_by_input_set
    (repository, snapshot, input_set, ordinal, entry, path, symbol, definition_kind,
     target, locator)
SELECT i.repository, i.snapshot,
    COALESCE((SELECT MIN(b.input_version) FROM basis_input b
        WHERE b.repository = i.repository AND b.snapshot = i.snapshot
            AND b.kind = 'extractor_input_set'), ''),
    i.ordinal, i.entry, i.path, i.symbol, i.definition_kind, i.target, i.locator
FROM index_entry i;

DROP TABLE index_entry;
ALTER TABLE index_entry_by_input_set RENAME TO index_entry;

CREATE INDEX index_entry_by_symbol ON index_entry (repository, snapshot, input_set, entry, symbol);
CREATE INDEX index_entry_by_target ON index_entry (repository, snapshot, input_set, entry, target);
CREATE INDEX index_entry_by_path ON index_entry (repository, snapshot, input_set, path);
