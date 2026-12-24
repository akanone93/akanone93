INSERT INTO connector.credential (connector_id, name, format, fingerprint, state, valid_from,
    expires_at, tested_at, change_id)
SELECT $1, n.name, n.format, n.fingerprint, n.state, connector.at(n.valid_from),
    connector.at(n.expires_at), connector.at(n.tested_at), n.change_id
FROM jsonb_to_record($2::text::jsonb) AS n (name text, format text, fingerprint text, state text,
    valid_from bigint, expires_at bigint, tested_at bigint, change_id text)
ON CONFLICT (connector_id, name, fingerprint) DO UPDATE SET state = EXCLUDED.state,
    valid_from = EXCLUDED.valid_from, expires_at = EXCLUDED.expires_at,
    tested_at = EXCLUDED.tested_at,
    change_id = coalesce(EXCLUDED.change_id, credential.change_id)
