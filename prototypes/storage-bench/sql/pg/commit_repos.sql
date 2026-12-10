SELECT id, repo_id FROM commits WHERE id = ANY ($1::bigint[])
