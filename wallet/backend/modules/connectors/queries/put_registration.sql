INSERT INTO connector.registration AS r
    (connector_id, types, document_id, digest, program, gate, version, build_id, rules,
    callback_path)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::jsonb, $10)
ON CONFLICT (connector_id) DO UPDATE SET types = $2, document_id = $3, digest = $4, program = $5,
    gate = $6, version = $7, build_id = $8, rules = $9::text::jsonb
