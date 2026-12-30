UPDATE connector.registration SET use = $2,
    draining_since = CASE WHEN $2 = 'draining' THEN $3 ELSE draining_since END
WHERE connector_id = $1 AND use <> $2
