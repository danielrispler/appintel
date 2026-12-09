SELECT c.id, c.key, c.subject_id, c.object_id, c.status FROM claim c
WHERE c.unit_version_id IN rarray(?1) AND c.object_id IS NOT NULL
