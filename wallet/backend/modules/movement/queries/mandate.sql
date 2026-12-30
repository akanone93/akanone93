SELECT party, owner, destination, currency, most, rhythm, state, last_execution, content_hash
FROM movement.mandate WHERE id = $1
LIMIT 1
