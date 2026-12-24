SELECT v.party_id, (extract(epoch FROM v.opened_at) * 1000)::bigint, (extract(epoch FROM v.expires_at) * 1000)::bigint, v.shown, v.restriction,
    CASE WHEN v.closed_at IS NOT NULL THEN 'closed'
         WHEN v.expires_at <= transaction_timestamp() THEN 'expired' ELSE 'open' END
FROM operations.view AS v WHERE v.id = $1 AND v.person_id = $2
LIMIT 1
