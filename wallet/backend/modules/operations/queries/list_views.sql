SELECT v.id::text, (extract(epoch FROM v.opened_at) * 1000)::bigint, v.role_code, v.reason FROM operations.view AS v
WHERE v.party_id = $1 AND v.shown = 'all'
  AND ($2::uuid IS NULL OR (v.opened_at, v.id) <
      (SELECT c.opened_at, c.id FROM operations.view AS c WHERE c.id = $2 AND c.party_id = $1))
ORDER BY v.opened_at DESC, v.id DESC
LIMIT 51
