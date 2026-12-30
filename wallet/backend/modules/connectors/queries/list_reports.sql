SELECT c.id, c.report::text FROM connector.conformance_report AS c
WHERE ($1::text IS NULL OR c.connector_name = $1) AND ($2::uuid IS NULL OR c.id > $2)
ORDER BY c.id
LIMIT $3
