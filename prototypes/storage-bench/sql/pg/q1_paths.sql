WITH RECURSIVE {edges}
paths (node, nodes, claims, depth) AS (
  SELECT $2::bigint, ARRAY[$2::bigint], ARRAY[]::bigint[], 0
  UNION ALL
  SELECT e.dst, p.nodes || e.dst, p.claims || e.claim_id, p.depth + 1
  FROM paths p JOIN edges e ON e.src = p.node
  WHERE p.depth < $3 AND e.dst <> ALL (p.nodes)
)
SELECT p.claims FROM paths p JOIN entity t ON t.id = p.node
WHERE p.depth > 0 AND t.kind = 'external_host' AND $1::bigint[] IS NOT NULL
