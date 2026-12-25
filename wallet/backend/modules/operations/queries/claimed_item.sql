SELECT i.subject_id, i.party_id, i.kind, i.reason_code FROM operations.item AS i
WHERE i.id = $1 AND i.claimed_by = $2 AND i.state = 'claimed'
  AND i.last_activity_at >= transaction_timestamp() - make_interval(secs => $3::bigint)
LIMIT 1
