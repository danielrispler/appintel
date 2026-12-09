WITH a AS MATERIALIZED (SELECT key, status FROM claim WHERE run_id = ?1),
b AS MATERIALIZED (SELECT key, status FROM claim WHERE run_id = ?2)
SELECT a.key, a.status, b.status FROM a LEFT JOIN b ON b.key = a.key
WHERE a.status IS NOT b.status
UNION ALL
SELECT b.key, NULL, b.status FROM b WHERE NOT EXISTS (SELECT 1 FROM a WHERE a.key = b.key)
ORDER BY 1
