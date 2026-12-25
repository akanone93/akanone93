SELECT c.id FROM connector.call AS c
WHERE c.connector_id = $1 AND c.operation = $2 AND c.state = 'waiting' AND c.next_attempt_at <= $3
ORDER BY c.request_number
LIMIT $4
