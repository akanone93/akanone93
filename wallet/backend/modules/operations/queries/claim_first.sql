UPDATE operations.item SET state = 'claimed', claimed_by = $2, claimed_at = transaction_timestamp(),
    last_activity_at = transaction_timestamp(), etag = etag + 1
WHERE id = (
    SELECT i.id FROM operations.item AS i
    WHERE i.id = ANY($1) AND i.state IN ('new', 'returned', 'escalated')
      AND NOT EXISTS (SELECT FROM operations.decided AS d
          WHERE d.subject_id = i.subject_id AND d.person_id = $2)
    ORDER BY i.priority, i.deadline_at, i.id
    LIMIT 1 FOR UPDATE SKIP LOCKED)
RETURNING id, kind, subject_id, party_id, reason_code
