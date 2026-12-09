SELECT claim_id, kind, path, line_start, line_end FROM evidence
WHERE claim_id = ANY ($1::bigint[]) ORDER BY claim_id, id
