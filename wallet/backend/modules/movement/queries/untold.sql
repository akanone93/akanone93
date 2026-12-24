SELECT id FROM movement.mandate WHERE state = 'ended' AND NOT guard_ended
ORDER BY id LIMIT $1
