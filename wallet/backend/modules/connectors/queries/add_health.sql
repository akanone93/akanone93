INSERT INTO connector.health (connector_id, since, changed_by) VALUES ($1, $2, 'system')
ON CONFLICT (connector_id) DO NOTHING
