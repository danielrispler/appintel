WITH RECURSIVE {edges}
r (node, depth) AS (
  SELECT $2::bigint, 0
  UNION
  SELECT e.dst, r.depth + 1 FROM r JOIN edges e ON e.src = r.node WHERE r.depth < $3
)
SELECT DISTINCT r.node FROM r JOIN entity t ON t.id = r.node
WHERE r.depth > 0 AND t.kind = 'external_host' AND $1::bigint[] IS NOT NULL
ORDER BY 1
