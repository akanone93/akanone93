SELECT m.id, l.mandate_id, l.execution, d.content_hash
FROM movement.movement AS m
JOIN movement.quote_mandate AS l ON l.quote_id = m.quote_id
JOIN movement.mandate AS d ON d.id = l.mandate_id
WHERE m.id = ANY ($1)
LIMIT cardinality($1)
