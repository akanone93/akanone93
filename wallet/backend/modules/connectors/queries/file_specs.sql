SELECT coalesce(r.rules -> 'files', '[]')::text FROM connector.registration AS r
WHERE r.connector_id = $1 AND r.use IN ('active', 'draining')
LIMIT 1
