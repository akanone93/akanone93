INSERT INTO connector.file (id, connector_id, kind, owner, name, state, day, expected_at)
VALUES ($1, $2, $3, $4, '', 'expected', $5::text::date, $6)
ON CONFLICT (connector_id, kind, day) WHERE day IS NOT NULL DO NOTHING
