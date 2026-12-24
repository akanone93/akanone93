SELECT f.connector_id, f.kind, f.owner, f.name, f.sha256, f.sealed, f.next_line, f.state,
    f.file_number, f.size, coalesce(connector.ms(f.expected_at), 0)
FROM connector.file AS f WHERE f.id = $1
LIMIT 1
