SELECT c.id, connector.call_json(c.id, false) FROM connector.call AS c
WHERE ($1::text IS NULL OR c.connector_id = $1) AND ($2::text IS NULL OR c.state = $2)
    AND ($3::text IS NULL OR c.class = $3) AND ($4::text IS NULL OR c.movement_id = $4)
    AND ($5::timestamptz IS NULL OR c.created_at >= $5)
    AND ($6::timestamptz IS NULL OR c.created_at < $6)
    AND ($7::uuid IS NULL OR c.id > $7) AND ($8::text IS NULL OR c.owner = $8)
ORDER BY c.id
LIMIT $9
