SELECT coalesce(r.rules -> 'hours', '[]')::text FROM connector.registration AS r
WHERE r.connector_id = $1
LIMIT 1
