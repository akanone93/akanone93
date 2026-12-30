UPDATE operations.adjustment SET state = $2, movement_id = $3
WHERE id = $1 AND state = 'approved'
