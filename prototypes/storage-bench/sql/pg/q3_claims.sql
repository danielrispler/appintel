SELECT c.id, c.key, c.status, rc.role FROM requirement_claim rc JOIN claim c ON c.id = rc.claim_id
WHERE rc.requirement_id = $2 AND c.unit_version_id IN {snap}
ORDER BY c.id
