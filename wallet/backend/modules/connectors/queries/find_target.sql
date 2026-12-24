SELECT t.connector_id, t.owner, t.state, t.cause_id FROM connector.target AS t
WHERE t.target_ref = $1
LIMIT 1
