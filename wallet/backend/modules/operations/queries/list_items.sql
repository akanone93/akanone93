SELECT i.kind, i.subject_id, i.party_id, i.priority, i.reason_code,
    (extract(epoch FROM i.deadline_at) * 1000)::bigint,
    i.state, i.claimed_by,
    (extract(epoch FROM i.claimed_at) * 1000)::bigint,
    CASE WHEN transaction_timestamp() >= i.deadline_at THEN 'red'
         WHEN i.deadline_at - transaction_timestamp()
              <= (i.deadline_at - i.created_at) * ($2::integer / 100.0) THEN 'amber'
         ELSE 'green' END,
    i.etag, i.proposal, i.id
FROM operations.item AS i
WHERE i.kind = ANY($1) AND ($3::text IS NULL OR i.state = $3)
  AND ($4::text IS NULL OR (i.priority, i.deadline_at, i.id) >
      (SELECT c.priority, c.deadline_at, c.id FROM operations.item AS c WHERE c.id = $4))
ORDER BY i.priority, i.deadline_at, i.id
LIMIT 51
