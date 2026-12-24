SELECT i.subject_id, i.party_id, i.kind, i.reason_code FROM operations.item AS i
WHERE i.id = $1 AND i.claimed_by = $2 AND i.state = 'claimed'
LIMIT 1
