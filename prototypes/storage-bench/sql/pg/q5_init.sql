INSERT INTO q5_reach (cat, node, dist, via, prev)
SELECT id, id, 0, NULL, NULL FROM entity WHERE kind = 'data_category'
