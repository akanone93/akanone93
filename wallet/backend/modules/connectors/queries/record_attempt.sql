UPDATE connector.attempt SET external_code = n.external_code, request_hash = n.request_hash,
    answer_hash = n.answer_hash, masked = coalesce(n.masked, '[]')
FROM jsonb_to_record($4::text::jsonb) AS n (external_code text, request_hash text,
    answer_hash text, masked jsonb)
WHERE call_id = $1 AND kind = $2 AND number = $3
