UPDATE operations.item SET overdue_told = true
WHERE id IN (SELECT i.id FROM operations.item AS i
    WHERE i.state <> 'decided' AND NOT i.overdue_told AND i.deadline_at <= transaction_timestamp()
    ORDER BY i.deadline_at LIMIT 100 FOR UPDATE SKIP LOCKED)
RETURNING id, kind, subject_id
