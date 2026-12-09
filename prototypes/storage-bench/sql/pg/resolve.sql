INSERT INTO {table}
WITH RECURSIVE chain (cid, d, cp) AS (
  SELECT c.id, 0, c.checkpoint_id FROM commits c WHERE c.id = ANY ($1::bigint[])
  UNION ALL
  SELECT p.parent_id, chain.d + 1, chain.cp
  FROM chain JOIN commit_parent p ON p.commit_id = chain.cid AND p.ord = 0
  WHERE chain.cid <> chain.cp
),
rows AS (
  SELECT md.unit_id, md.unit_version_id, chain.d FROM chain JOIN manifest_delta md ON md.commit_id = chain.cid
  UNION ALL
  SELECT mf.unit_id, mf.unit_version_id, chain.d FROM chain JOIN manifest_full mf ON mf.commit_id = chain.cid WHERE chain.cid = chain.cp
)
SELECT unit_version_id FROM (
  SELECT DISTINCT ON (unit_id) unit_id, unit_version_id FROM rows ORDER BY unit_id, d
) latest WHERE unit_version_id IS NOT NULL
