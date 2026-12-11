-- Findings 4 and 5 of the M3 Codex review, round 3 (#111), guarded, not
-- redesigned. Migration 012 gave each existing index row the input set its
-- snapshot's basis held, which may be another run's (an interrupted broad
-- run's, say), and rows written under version 12 cannot be told from those.
-- So every row present now is legacy data: an evaluation does not decide
-- erasure reach on it, and says to re-analyze. An analysis replaces the
-- index of its own input set, whose new rows are not legacy.

ALTER TABLE index_entry ADD COLUMN legacy INTEGER NOT NULL DEFAULT 0;
UPDATE index_entry SET legacy = 1;
