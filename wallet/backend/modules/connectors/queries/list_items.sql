SELECT i.id, connector.item_json(i.id) FROM connector.open_item AS i
WHERE ($1::text IS NULL OR i.connector_id = $1) AND ($2::text IS NULL OR i.kind = $2)
    AND ($3::text IS NULL OR i.state = $3) AND ($4::timestamptz IS NULL OR i.opened_at < $4)
    AND ($5::uuid IS NULL OR i.id > $5)
ORDER BY i.id
LIMIT $6
