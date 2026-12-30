SELECT id FROM movement.movement WHERE principal = $1 AND idempotency_key = $2
LIMIT 1
