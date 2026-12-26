SELECT a.row_id, a.party_id, a.training_due_at FROM agents.agent AS a
WHERE a.row_id > $1 AND a.state IN ('training', 'active', 'suspended')
    AND a.training_due_at > transaction_timestamp()
    AND a.training_due_at <= transaction_timestamp() + $2::bigint * interval '1 second'
    AND a.training_reminded_for IS DISTINCT FROM a.training_due_at
ORDER BY a.row_id
LIMIT $3
