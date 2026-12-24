INSERT INTO connector.inbound (id, connector_id, name, callback_ref, message_key, raw_hash,
    owner, result, request_key, external_ref, subject_key, position, received_at, occurred_at,
    answer_by, sealed, next_attempt_at)
SELECT n.id, n.connector_id, n.name, n.callback_ref, n.message_key, n.raw_hash, n.owner,
    n.result, n.request_key, n.external_ref,
    coalesce(n.request_key, n.external_ref, n.id::text), n.position, connector.at(n.now),
    connector.at(n.occurred_at), connector.at(n.answer_by),
    CASE WHEN jsonb_typeof(n.sealed) = 'array'
        THEN ARRAY(SELECT jsonb_array_elements_text(n.sealed)) END,
    connector.at(n.now)
FROM jsonb_to_record($1::text::jsonb) AS n (id uuid, connector_id text, name text,
    callback_ref text, message_key text, raw_hash text, owner text, result boolean,
    request_key text, external_ref text, position bigint, now bigint, occurred_at bigint,
    answer_by bigint, sealed jsonb)
