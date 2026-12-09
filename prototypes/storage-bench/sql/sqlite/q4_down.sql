WITH RECURSIVE {edges}
r (node, depth) AS (
  SELECT value, 0 FROM rarray(?2)
  UNION
  SELECT e.dst, r.depth + 1 FROM r JOIN edges e ON e.src = r.node WHERE r.depth < 6
)
SELECT DISTINCT node FROM r ORDER BY 1
