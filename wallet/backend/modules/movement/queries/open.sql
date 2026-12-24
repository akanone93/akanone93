SELECT id FROM movement.movement
WHERE state = 'received' AND created_ms <= $1
ORDER BY created_ms, id LIMIT $2
