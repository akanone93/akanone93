UPDATE connector.breaker SET state = $3, pause_ms = $4, good = $5, next_probe_at = $6,
    since = CASE WHEN $3 = 'passing' THEN $7 ELSE since END
WHERE connector_id = $1 AND operation = $2
