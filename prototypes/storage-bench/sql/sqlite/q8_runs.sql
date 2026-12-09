SELECT r.id, r.commit_id, r.started_at, count(l.id),
       COALESCE(sum(l.tokens_in), 0), COALESCE(sum(l.tokens_out), 0),
       COALESCE(sum(l.cost), 0), COALESCE(sum(l.ms), 0)
FROM run r LEFT JOIN llm_call l ON l.run_id = r.id
WHERE r.repo_id = ?1
GROUP BY r.id, r.commit_id, r.started_at
ORDER BY r.id
