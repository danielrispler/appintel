SELECT claim_id, kind, path, line_start, line_end FROM evidence
WHERE claim_id IN rarray(?1) ORDER BY claim_id, id
