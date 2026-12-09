WITH fa AS MATERIALIZED (
  SELECT DISTINCT c.key, c.status FROM claim c
  JOIN unit_version uv ON uv.id = c.unit_version_id JOIN unit u ON u.id = uv.unit_id
  WHERE c.unit_version_id IN {snap} AND u.kind = 'flow'
),
fb AS MATERIALIZED (
  SELECT DISTINCT c.key, c.status FROM claim c
  JOIN unit_version uv ON uv.id = c.unit_version_id JOIN unit u ON u.id = uv.unit_id
  WHERE c.unit_version_id IN {snap_b} AND u.kind = 'flow'
)
SELECT 0 AS side, fa.key, fa.status FROM fa WHERE NOT EXISTS (SELECT 1 FROM fb WHERE fb.key = fa.key)
UNION ALL
SELECT 1 AS side, fb.key, fb.status FROM fb WHERE NOT EXISTS (SELECT 1 FROM fa WHERE fa.key = fb.key)
ORDER BY 1, 2, 3
