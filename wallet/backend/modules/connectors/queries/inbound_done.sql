UPDATE connector.inbound SET claimed_until = NULL,
    state = CASE WHEN $2 THEN 'handled' WHEN state = 'stored' THEN 'waiting' ELSE state END,
    handled_at = CASE WHEN $2 THEN $3::timestamptz END,
    sealed = CASE WHEN $2 THEN NULL ELSE sealed END,
    next_attempt_at = $4
WHERE id = $1 AND state NOT IN ('handled', 'dismissed')
