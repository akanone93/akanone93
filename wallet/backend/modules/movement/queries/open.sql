SELECT id, created_ms FROM movement.movement
WHERE state = 'received' AND created_ms <= $1 AND (created_ms, id) > ($3, $4)
ORDER BY created_ms, id LIMIT $2
