SELECT r.connector_id FROM connector.registration AS r
WHERE r.connector_id = $1 AND 'assistant' = ANY (r.types)
LIMIT 1
