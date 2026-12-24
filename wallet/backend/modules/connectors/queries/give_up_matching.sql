UPDATE connector.inbound SET state = 'unmatched', claimed_until = NULL
WHERE id IN (SELECT c.id FROM connector.inbound AS c
    WHERE c.state = 'waiting' AND c.result AND c.call_id IS NULL AND c.received_at <= $1
    ORDER BY c.received_at
    LIMIT $2)
RETURNING id, connector_id
