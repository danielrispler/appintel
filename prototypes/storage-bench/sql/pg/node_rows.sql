SELECT id, kind FROM entity WHERE id = ANY ($1::bigint[])
