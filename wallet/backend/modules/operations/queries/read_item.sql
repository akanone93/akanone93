SELECT i.kind, i.subject_id, i.party_id, i.priority, i.reason_code,
    (extract(epoch FROM i.deadline_at) * 1000)::bigint,
    i.state, i.claimed_by,
    (extract(epoch FROM i.claimed_at) * 1000)::bigint,
    CASE WHEN transaction_timestamp() >= i.deadline_at THEN 'red'
         WHEN i.deadline_at - transaction_timestamp()
              <= (i.deadline_at - i.created_at) * ($2::integer / 100.0) THEN 'amber'
         ELSE 'green' END,
    i.etag, i.proposal
FROM operations.item AS i WHERE i.id = $1
LIMIT 1
