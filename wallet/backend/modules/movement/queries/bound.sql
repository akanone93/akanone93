SELECT l.mandate_id, l.execution, d.content_hash, q.content_hash, q.movement_type
FROM movement.quote AS q
JOIN movement.quote_mandate AS l ON l.quote_id = q.id
JOIN movement.mandate AS d ON d.id = l.mandate_id
WHERE q.id = $1
LIMIT 1
