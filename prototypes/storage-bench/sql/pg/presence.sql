SELECT (SELECT count(*) FROM commits WHERE id = $1),
       (SELECT count(*) FROM run WHERE id = $2),
       (SELECT count(*) FROM unit_version WHERE id = ANY ($3::bigint[])),
       (SELECT count(*) FROM claim WHERE id = ANY ($4::bigint[])),
       (SELECT count(*) FROM evidence WHERE id = ANY ($5::bigint[])),
       (SELECT count(*) FROM blob WHERE id = ANY ($6::bigint[])),
       (SELECT count(*) FROM manifest_delta WHERE commit_id = $1) + (SELECT count(*) FROM manifest_full WHERE commit_id = $1) + (SELECT count(*) FROM commit_unit WHERE commit_id = $1)
