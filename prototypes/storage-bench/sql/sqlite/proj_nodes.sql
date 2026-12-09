SELECT id, kind FROM entity WHERE repo_id IN (SELECT repo_id FROM commits WHERE id IN rarray(?1))
