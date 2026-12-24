SELECT created_ms FROM movement.movement
WHERE source = $1 AND destination = $2 AND amount = $3 AND created_ms > $4
ORDER BY created_ms DESC LIMIT 1
