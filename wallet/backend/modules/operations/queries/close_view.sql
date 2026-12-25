UPDATE operations.view SET closed_at = transaction_timestamp()
WHERE id = $1 AND person_id = $2 AND closed_at IS NULL AND expires_at > transaction_timestamp()
