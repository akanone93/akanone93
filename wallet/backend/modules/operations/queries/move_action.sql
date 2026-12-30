UPDATE operations.action SET state = $3,
    sent_at = CASE WHEN $3 = 'sent' THEN transaction_timestamp() ELSE sent_at END, approver = coalesce(approver, $4),
    refusal = coalesce($5, refusal)
WHERE id = $1 AND state = $2
