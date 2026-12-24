UPDATE operations.item SET state = 'proposed', proposal = $2, proposed_by = $3, change_id = $4,
    last_activity_at = transaction_timestamp(), etag = etag + 1
WHERE id = $1 AND etag = $5 AND state = 'claimed' AND claimed_by = $3
