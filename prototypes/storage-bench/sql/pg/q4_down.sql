WITH RECURSIVE {edges}
r (node, depth) AS (
  SELECT unnest($2::bigint[]), 0
  UNION
  SELECT e.dst, r.depth + 1 FROM r JOIN edges e ON e.src = r.node WHERE r.depth < 6
)
SELECT DISTINCT node FROM r WHERE $1::bigint[] IS NOT NULL ORDER BY 1
