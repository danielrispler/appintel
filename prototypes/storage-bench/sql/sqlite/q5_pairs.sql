WITH RECURSIVE back (cat, host, node, claim, step) AS (
  SELECT r.cat, r.node, r.prev, r.via, r.dist FROM q5_reach r JOIN entity t ON t.id = r.node
  WHERE t.kind = 'external_host' AND r.dist > 0
  UNION ALL
  SELECT b.cat, b.host, r.prev, r.via, r.dist FROM back b JOIN q5_reach r ON r.cat = b.cat AND r.node = b.node
  WHERE r.dist > 0
)
SELECT cat, host, step, claim FROM back ORDER BY cat, host, step
