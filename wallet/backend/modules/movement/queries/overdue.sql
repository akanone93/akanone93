SELECT m.id FROM movement.movement AS m
JOIN movement.quote AS q ON q.id = m.quote_id
WHERE m.state = 'awaiting_approval' AND q.expires_ms <= $1
    AND NOT EXISTS (SELECT FROM movement.approval AS a WHERE a.movement_id = m.id)
ORDER BY m.created_ms, m.id LIMIT $2
