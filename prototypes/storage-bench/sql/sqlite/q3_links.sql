SELECT l.dst_claim_id, l.kind, 0, o.id, o.status FROM claim_link l JOIN claim o ON o.id = l.src_claim_id
WHERE l.dst_claim_id IN rarray(?2) AND l.kind IN ('contradicts', 'supersedes')
UNION ALL
SELECT l.src_claim_id, l.kind, 1, o.id, o.status FROM claim_link l JOIN claim o ON o.id = l.dst_claim_id
WHERE l.src_claim_id IN rarray(?2) AND l.kind IN ('contradicts', 'supersedes')
