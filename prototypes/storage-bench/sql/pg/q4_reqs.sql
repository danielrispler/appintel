SELECT DISTINCT rc.requirement_id FROM claim c JOIN requirement_claim rc ON rc.claim_id = c.id
WHERE c.subject_id = ANY ($2::bigint[]) AND c.unit_version_id IN {snap}
ORDER BY 1
