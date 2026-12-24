SELECT t.target_ref FROM connector.target AS t
WHERE t.connector_id = $1 AND t.owner = $2 AND t.state = 'active'
LIMIT 1
