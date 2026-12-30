UPDATE operations.item SET state = 'returned', claimed_by = NULL, claimed_at = NULL,
    last_activity_at = NULL, proposal = NULL, proposed_by = NULL, change_id = NULL,
    etag = etag + 1
WHERE id = $1 AND etag = $2 AND state = 'proposed'
