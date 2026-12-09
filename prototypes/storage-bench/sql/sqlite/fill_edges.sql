INSERT INTO edges (claim_id, src, dst)
SELECT c.id, c.subject_id, c.object_id FROM claim c
WHERE c.unit_version_id IN {snap} AND c.object_id IS NOT NULL AND c.status <> 'retracted'
