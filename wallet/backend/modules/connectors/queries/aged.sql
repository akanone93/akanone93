UPDATE connector.call AS c SET alerted = true
WHERE c.id IN (SELECT a.id FROM connector.call AS a
    WHERE a.state IN ('accepted', 'unknown') AND a.movement_id IS NULL AND NOT a.alerted
        AND a.created_at <= $1
    ORDER BY a.created_at
    LIMIT $2)
RETURNING c.id, c.connector_id, c.operation, connector.ms(c.created_at)
