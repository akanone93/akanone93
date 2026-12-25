UPDATE operations.item SET state = 'decided', claimed_by = NULL, claimed_at = NULL,
    last_activity_at = NULL, decision = $2, decided_by = coalesce(proposed_by, $3),
    approved_by = CASE WHEN proposed_by IS NOT NULL THEN $3 END,
    decided_at = transaction_timestamp(), etag = etag + 1
WHERE id = $1 AND state = $4 AND etag = $5
