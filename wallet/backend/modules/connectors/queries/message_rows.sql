SELECT c.id, c.raw_hash, c.state, c.answer FROM connector.inbound AS c
WHERE c.connector_id = $1 AND c.message_key = $2
ORDER BY c.id
LIMIT 100
