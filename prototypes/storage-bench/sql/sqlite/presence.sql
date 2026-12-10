SELECT (SELECT count(*) FROM commits WHERE id = ?1),
       (SELECT count(*) FROM run WHERE id = ?2),
       (SELECT count(*) FROM unit_version WHERE id IN rarray(?3)),
       (SELECT count(*) FROM claim WHERE id IN rarray(?4)),
       (SELECT count(*) FROM evidence WHERE id IN rarray(?5)),
       (SELECT count(*) FROM blob WHERE id IN rarray(?6)),
       (SELECT count(*) FROM manifest_delta WHERE commit_id = ?1) + (SELECT count(*) FROM manifest_full WHERE commit_id = ?1) + (SELECT count(*) FROM commit_unit WHERE commit_id = ?1)
