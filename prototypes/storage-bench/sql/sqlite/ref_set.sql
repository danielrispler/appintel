INSERT INTO refs (repo_id, name, head) VALUES (?1, ?2, ?3) ON CONFLICT (repo_id, name) DO UPDATE SET head = excluded.head
