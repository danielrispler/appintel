-- Ticket #169. The index rows migration 013 marked legacy may be another
-- run's, so they are dropped. A run keeps its inputs only if its extractor
-- input set has an index written since: the others' index is dropped here, or
-- was replaced while there was one per snapshot. A run without its own inputs,
-- like one from before migration 011, is not evaluated; it is analysed again.
-- A run whose index is truly empty is analysed again once too, as it cannot be
-- told from those.

DELETE FROM run_input WHERE run_id NOT IN (
    SELECT r.run_id FROM analysis_run r
    JOIN run_input s ON s.run_id = r.run_id AND s.kind = 'extractor_input_set'
    JOIN index_entry i ON i.repository = r.repository AND i.snapshot = r.snapshot
        AND i.input_set = s.input_version
    WHERE i.legacy = 0
);

DELETE FROM index_entry WHERE legacy = 1;
ALTER TABLE index_entry DROP COLUMN legacy;
