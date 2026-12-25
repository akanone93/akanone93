UPDATE operations.item SET state = 'decided', claimed_by = NULL, claimed_at = NULL,
    last_activity_at = NULL, etag = etag + 1, decided_at = transaction_timestamp()
WHERE id = $1 AND kind = ANY($2) AND state <> 'decided'
RETURNING kind, subject_id, party_id, reason_code
