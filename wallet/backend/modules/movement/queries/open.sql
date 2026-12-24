SELECT m.id, m.created_ms FROM movement.movement AS m
WHERE (m.state = 'received' OR (m.state = 'awaiting_approval' AND EXISTS
        (SELECT FROM movement.approval AS a
            WHERE a.movement_id = m.id AND a.decision = 'approve')))
    AND m.created_ms <= $1 AND (m.created_ms, m.id) > ($3, $4)
ORDER BY m.created_ms, m.id LIMIT $2
