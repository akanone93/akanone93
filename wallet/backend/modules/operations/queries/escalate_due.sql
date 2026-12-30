UPDATE operations.item SET state = 'escalated', claimed_by = NULL, claimed_at = NULL,
    last_activity_at = NULL, auto_escalated = true, etag = etag + 1
WHERE id IN (SELECT i.id FROM operations.item AS i
    WHERE i.state IN ('new', 'claimed') AND NOT i.auto_escalated
      AND i.deadline_at <= transaction_timestamp() + make_interval(secs => $1::bigint)
    ORDER BY i.deadline_at LIMIT 100 FOR UPDATE SKIP LOCKED)
RETURNING id, kind, subject_id
