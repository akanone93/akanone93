-- Every lane of a connector and target gets its oldest first, so that a slow one with many
-- waiting calls holds up no other.
SELECT d.id FROM (
    SELECT c.id, c.next_attempt_at, row_number() OVER (
        PARTITION BY c.connector_id, c.target_ref ORDER BY c.next_attempt_at) AS n
    FROM connector.call AS c
    WHERE c.state = 'waiting' AND c.next_attempt_at <= $1
        -- Requests of an operation with way `file` leave only in a payment file.
        AND NOT EXISTS (SELECT 1 FROM connector.registration AS r
            WHERE r.connector_id = c.connector_id
                AND coalesce(r.rules -> 'outgoing', '[]') ? c.operation)) AS d
ORDER BY d.n, d.next_attempt_at
LIMIT $2
