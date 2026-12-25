INSERT INTO connector.file (id, connector_id, kind, direction, owner, name, line_count, state)
VALUES ($1, $2, $3, 'out', 'connector', $4, $5, 'prepared')
ON CONFLICT (connector_id, name) WHERE direction = 'out' DO NOTHING
