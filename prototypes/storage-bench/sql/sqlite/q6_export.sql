SELECT c.id, c.key, c.unit_version_id, c.run_id, c.subject_id, c.predicate, c.object_id, c.value,
       c.status, c.confidence, ev.id, ev.kind, ev.path, ev.line_start, ev.line_end, ev.blob_id
FROM claim c LEFT JOIN evidence ev ON ev.claim_id = c.id
WHERE c.unit_version_id IN {snap}
ORDER BY c.id, ev.id
