UPDATE message.email_state SET confirmed_at = transaction_timestamp(), code_hash = NULL
WHERE party_id = $1 AND code_hash = $2 AND code_expires_at > transaction_timestamp()
RETURNING true
