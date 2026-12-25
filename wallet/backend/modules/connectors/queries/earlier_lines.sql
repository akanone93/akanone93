SELECT p.id, p.line_hashes
FROM connector.file AS f
JOIN connector.file AS p ON p.connector_id = f.connector_id AND p.kind = f.kind
    AND p.state = 'processed' AND p.id <> f.id
    AND (p.file_number = f.file_number OR p.name = f.name)
WHERE f.id = $1 AND f.accepted
ORDER BY p.processed_at DESC
LIMIT 1
