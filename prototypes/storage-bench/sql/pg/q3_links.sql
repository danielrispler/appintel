SELECT l.dst_claim_id, l.kind, 0, o.id, o.status FROM claim_link l JOIN claim o ON o.id = l.src_claim_id
WHERE l.dst_claim_id = ANY ($2::bigint[]) AND l.kind IN ('contradicts', 'supersedes') AND $1::bigint[] IS NOT NULL
UNION ALL
SELECT l.src_claim_id, l.kind, 1, o.id, o.status FROM claim_link l JOIN claim o ON o.id = l.dst_claim_id
WHERE l.src_claim_id = ANY ($2::bigint[]) AND l.kind IN ('contradicts', 'supersedes')
