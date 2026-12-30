UPDATE operations.item SET state = $2, claimed_by = $3,
    claimed_at = CASE WHEN $3::text IS NULL THEN NULL
        WHEN claimed_by = $3 THEN claimed_at ELSE transaction_timestamp() END,
    last_activity_at = CASE WHEN $3::text IS NULL THEN NULL ELSE transaction_timestamp() END,
    draft = coalesce($4, draft), etag = etag + 1
WHERE id = $1 AND etag = $5
