INSERT INTO connector.call (id, connector_id, operation, mode, request_key, request_number, owner,
    owner_ref, movement_id, subject, value, purpose, content_hash, state, send_before,
    next_attempt_at, created_at, attempts, first_sent_at, last_sent_at, target_ref, target_version)
SELECT n.id, n.connector_id, n.operation, n.mode, n.request_key, n.request_number, n.owner,
    n.owner_ref, n.movement_id, n.subject, n.value, n.purpose, decode(n.content_hash, 'hex'),
    n.state, connector.at(n.send_before), connector.at(n.now), connector.at(n.now),
    CASE WHEN n.state = 'sending' THEN 1 ELSE 0 END,
    CASE WHEN n.state = 'sending' THEN connector.at(n.now) END,
    CASE WHEN n.state = 'sending' THEN connector.at(n.now) END, n.target_ref, n.target_version
FROM jsonb_to_record($1::text::jsonb) AS n (id uuid, connector_id text, operation text, mode text,
    request_key uuid, request_number bigint, owner text, owner_ref text, movement_id text,
    subject text, value boolean, purpose text, content_hash text, state text, send_before bigint,
    now bigint, target_ref text, target_version bigint)
ON CONFLICT DO NOTHING
