SELECT d.owner, q.expires_ms, m.id
FROM movement.quote AS q
JOIN movement.quote_mandate AS l ON l.quote_id = q.id
JOIN movement.mandate AS d ON d.id = l.mandate_id
LEFT JOIN movement.movement AS m ON m.quote_id = q.id
WHERE q.id = $1
LIMIT 1
