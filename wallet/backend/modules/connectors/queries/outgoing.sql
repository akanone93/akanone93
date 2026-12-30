SELECT o.name
FROM connector.registration AS r, jsonb_array_elements_text(r.rules -> 'outgoing') AS o (name)
WHERE r.connector_id = $1 AND r.use IN ('active', 'draining')
ORDER BY o.name
LIMIT 20
