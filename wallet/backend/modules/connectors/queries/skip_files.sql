INSERT INTO connector.skipped (connector_id, kind, file_number)
SELECT f.connector_id, f.kind, n FROM connector.file AS f,
    generate_series(connector.last_number(f.connector_id, f.kind) + 1,
        least(f.file_number - 1, connector.last_number(f.connector_id, f.kind) + 1000)) AS n
WHERE f.id = $1 AND f.state = 'waiting'
ON CONFLICT (connector_id, kind, file_number) DO NOTHING
