INSERT INTO message.message (id, origin, content, party_id, template_key, subject, topic,
    category, closure, language, release, sealed, happened, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
    transaction_timestamp() + make_interval(secs => $14::bigint))
ON CONFLICT (origin, party_id, template_key) DO NOTHING
