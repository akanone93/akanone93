INSERT INTO connector.file (id, connector_id, kind, owner, name, sha256, sealed, received_at,
    size, added_by, state)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'received')
