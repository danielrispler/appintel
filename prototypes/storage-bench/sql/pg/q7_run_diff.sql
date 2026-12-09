WITH a AS (SELECT key, status FROM claim WHERE run_id = $1),
b AS (SELECT key, status FROM claim WHERE run_id = $2)
SELECT COALESCE(a.key, b.key), a.status, b.status FROM a FULL OUTER JOIN b ON a.key = b.key
WHERE a.status IS DISTINCT FROM b.status
ORDER BY 1
