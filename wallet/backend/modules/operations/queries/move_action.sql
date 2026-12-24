UPDATE operations.action SET state = $3, approver = coalesce(approver, $4),
    refusal = coalesce($5, refusal)
WHERE id = $1 AND state = $2
