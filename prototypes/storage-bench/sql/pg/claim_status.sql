SELECT id, status FROM claim WHERE id = ANY ($1::bigint[])
