SELECT f.id FROM connector.file AS f
WHERE f.state = $1
ORDER BY f.connector_id, f.kind, f.file_number
LIMIT $2
