INSERT INTO message.email_state (party_id, address_hash, code_hash, code_expires_at, tries_left)
VALUES ($1, $2, $3, transaction_timestamp() + make_interval(secs => $4::bigint), $5)
ON CONFLICT (party_id) DO UPDATE SET address_hash = $2, code_hash = $3, confirmed_at = NULL,
    code_expires_at = transaction_timestamp() + make_interval(secs => $4::bigint),
    tries_left = $5
