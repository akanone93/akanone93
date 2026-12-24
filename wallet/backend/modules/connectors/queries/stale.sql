SELECT c.id, c.attempts FROM connector.call AS c
JOIN connector.operation AS o ON o.connector_id = c.connector_id AND o.name = c.operation
WHERE c.state = 'sending'
    AND c.last_sent_at + (o.timeout_ms + 500) * interval '1 millisecond' < $1
ORDER BY c.last_sent_at
LIMIT $2
