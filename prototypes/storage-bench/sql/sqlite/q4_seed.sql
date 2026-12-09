SELECT DISTINCT c.id, c.subject_id, c.object_id FROM evidence ev JOIN claim c ON c.id = ev.claim_id
WHERE ev.path = ?2 AND c.unit_version_id IN {snap}
