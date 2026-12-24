INSERT INTO connector.open_item (id, connector_id, kind, subject_ref) VALUES ($1, $2, $3, $4)
ON CONFLICT (subject_ref, kind) DO NOTHING
