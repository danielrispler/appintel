SELECT c.id, c.key, c.subject_id, c.predicate, c.object_id, c.value, c.status FROM claim c
WHERE c.subject_id = ANY ($2::bigint[])
  AND (c.object_id IS NULL OR c.object_id = ANY ($2::bigint[]))
  AND c.unit_version_id IN {snap}
ORDER BY c.id
