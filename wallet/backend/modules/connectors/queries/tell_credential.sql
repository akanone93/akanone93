INSERT INTO connector.credential_told (connector_id, name, fingerprint, step)
VALUES ($1, $2, $3, $4)
ON CONFLICT (connector_id, name, fingerprint, step) DO NOTHING
