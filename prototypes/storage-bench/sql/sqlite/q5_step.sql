INSERT INTO q5_reach (cat, node, dist, via, prev)
SELECT r.cat, e.dst, ?1 + 1, min(e.claim_id), r.node
FROM q5_reach r JOIN edges e ON e.src = r.node
WHERE r.dist = ?1 AND NOT EXISTS (SELECT 1 FROM q5_reach x WHERE x.cat = r.cat AND x.node = e.dst)
GROUP BY r.cat, e.dst
