UPDATE connector.inbound AS c SET call_id = k.id, next_attempt_at = $3
FROM connector.call AS k
WHERE c.id = $1 AND k.id = $2 AND k.connector_id = c.connector_id AND c.state = 'unmatched'
