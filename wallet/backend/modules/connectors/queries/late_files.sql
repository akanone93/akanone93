UPDATE connector.file SET state = 'missing'
WHERE id IN (SELECT f.id FROM connector.file AS f
    WHERE f.state = 'expected' AND f.expected_at <= $1 ORDER BY f.expected_at LIMIT $2)
RETURNING id, connector_id, kind, connector.ms(expected_at),
    coalesce(connector.last_number(connector_id, kind), 0) + 1
