SELECT f.id, connector.file_json(f.id) FROM connector.file AS f
WHERE ($1::text IS NULL OR f.connector_id = $1) AND ($2::text IS NULL OR f.kind = $2)
    AND ($3::text IS NULL OR f.state = $3) AND ($4::text IS NULL OR f.day = $4::date)
    AND ($5::uuid IS NULL OR f.id > $5)
ORDER BY f.id
LIMIT $6
