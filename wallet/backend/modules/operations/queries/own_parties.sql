SELECT DISTINCT l.party_id FROM operations.staff_link AS l
WHERE l.party_id = ANY($1)
  AND l.from_at <= transaction_timestamp()
  AND (l.until_at IS NULL OR l.until_at > transaction_timestamp())
  AND (l.person_id = $2 OR (l.kind = 'own' AND l.unit = $3))
LIMIT 200
