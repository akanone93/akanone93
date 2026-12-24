SELECT c.id FROM connector.inbound AS c
WHERE (c.state IN ('stored', 'waiting') OR (c.state = 'unmatched' AND c.call_id IS NOT NULL))
    AND c.next_attempt_at <= $1
ORDER BY c.position, c.received_at
LIMIT $2
