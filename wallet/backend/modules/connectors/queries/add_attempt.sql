INSERT INTO connector.attempt (call_id, connector_id, operation, kind, number, purpose, sent_at,
    version, document_id)
SELECT n.call_id, n.connector_id, n.operation, n.kind, n.number, n.purpose, connector.at(n.now),
    n.version, n.document_id
FROM jsonb_to_record($1::text::jsonb) AS n (call_id uuid, connector_id text, operation text,
    kind text, number integer, purpose text, now bigint, version text, document_id text)
