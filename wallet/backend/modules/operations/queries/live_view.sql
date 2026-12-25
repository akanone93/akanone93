SELECT v.restriction FROM operations.view AS v
WHERE v.person_id = $1 AND v.party_id = $2 AND v.closed_at IS NULL
  AND v.expires_at > transaction_timestamp()
ORDER BY v.expires_at DESC LIMIT 1
