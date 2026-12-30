SELECT f.id FROM connector.file AS f
WHERE f.direction = 'in' AND f.connector_id = $1 AND f.kind = $2
    AND (f.sha256 = $3 OR ($3::text IS NULL AND f.state = 'refused' AND f.name = $4))
LIMIT 1
