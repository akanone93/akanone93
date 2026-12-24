SELECT c.id FROM connector.call AS c
WHERE c.state = 'waiting' AND c.next_attempt_at <= $1
    -- Requests of an operation with way `file` leave only in a payment file.
    AND NOT EXISTS (SELECT 1 FROM connector.registration AS r
        WHERE r.connector_id = c.connector_id
            AND coalesce(r.rules -> 'outgoing', '[]') ? c.operation)
ORDER BY c.next_attempt_at
LIMIT $2
