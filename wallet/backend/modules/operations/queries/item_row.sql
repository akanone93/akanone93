SELECT i.kind, i.subject_id, i.party_id, i.reason_code, i.state, i.claimed_by, i.etag,
    coalesce(i.last_activity_at >= transaction_timestamp() - make_interval(secs => $2::bigint), false)
FROM operations.item AS i WHERE i.id = $1
LIMIT 1
