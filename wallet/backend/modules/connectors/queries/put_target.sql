INSERT INTO connector.target AS t (target_ref, connector_id, owner, subject, way, host, port,
    path, sign_in_name, host_key_sha256, public_key, evidence)
SELECT n.target_ref, n.connector_id, n.owner, n.subject, n.way, n.host, n.port, n.path,
    n.sign_in_name, n.host_key_sha256, n.public_key, n.evidence
FROM jsonb_to_record($1::text::jsonb) AS n (target_ref text, connector_id text, owner text,
    subject text, way text, host text, port integer, path text, sign_in_name text,
    host_key_sha256 text, public_key text, evidence text)
ON CONFLICT (target_ref) DO UPDATE SET subject = EXCLUDED.subject, way = EXCLUDED.way,
    host = EXCLUDED.host, port = EXCLUDED.port, path = EXCLUDED.path,
    sign_in_name = EXCLUDED.sign_in_name, host_key_sha256 = EXCLUDED.host_key_sha256,
    public_key = EXCLUDED.public_key, evidence = EXCLUDED.evidence, state = 'pending',
    tested_at = NULL
    WHERE t.owner = EXCLUDED.owner AND t.connector_id = EXCLUDED.connector_id
        AND t.state <> 'removed'
