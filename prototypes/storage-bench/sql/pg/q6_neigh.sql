WITH {edges}
n1 AS (
  SELECT e.dst AS node FROM edges e WHERE e.src = $2
  UNION SELECT e.src FROM edges e WHERE e.dst = $2
),
n2 AS (
  SELECT e.dst AS node FROM edges e JOIN n1 ON e.src = n1.node
  UNION SELECT e.src FROM edges e JOIN n1 ON e.dst = n1.node
),
nn AS MATERIALIZED (
  SELECT $2::bigint AS node UNION SELECT node FROM n1 UNION SELECT node FROM n2
)
SELECT c.id, c.key, c.subject_id, c.predicate, c.object_id, c.value, c.status FROM claim c
WHERE c.subject_id IN (SELECT node FROM nn)
  AND (c.object_id IS NULL OR c.object_id IN (SELECT node FROM nn))
  AND c.unit_version_id IN {snap} AND $1::bigint[] IS NOT NULL
ORDER BY c.id
