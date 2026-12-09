WITH RECURSIVE
ea AS MATERIALIZED (
  SELECT c.key, c.subject_id AS src, c.object_id AS dst, c.status FROM claim c
  WHERE c.unit_version_id IN {snap} AND c.object_id IS NOT NULL
),
eb AS MATERIALIZED (
  SELECT c.key, c.subject_id AS src, c.object_id AS dst, c.status FROM claim c
  WHERE c.unit_version_id IN {snap_b} AND c.object_id IS NOT NULL
),
ra (node) AS (
  SELECT id FROM entity WHERE kind = 'data_category'
  UNION
  SELECT ea.dst FROM ra JOIN ea ON ea.src = ra.node WHERE ea.status <> 'retracted'
),
rb (node) AS (
  SELECT id FROM entity WHERE kind = 'data_category'
  UNION
  SELECT eb.dst FROM rb JOIN eb ON eb.src = rb.node WHERE eb.status <> 'retracted'
)
SELECT 0 AS side, ea.key, ea.status FROM ea
WHERE ea.src IN (SELECT node FROM ra) AND NOT EXISTS (SELECT 1 FROM eb WHERE eb.key = ea.key)
UNION
SELECT 1 AS side, eb.key, eb.status FROM eb
WHERE eb.src IN (SELECT node FROM rb) AND NOT EXISTS (SELECT 1 FROM ea WHERE ea.key = eb.key)
ORDER BY 1, 2, 3
