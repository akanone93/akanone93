INSERT INTO operations.item AS i (id, kind, subject_id, party_id, priority, reason_code, deadline_at)
VALUES ($1, $2, $3, $4, $5, $6,
    coalesce(to_timestamp($7::bigint / 1000.0),
             transaction_timestamp() + make_interval(secs => $8::bigint)))
ON CONFLICT (id) DO UPDATE SET
    priority = least(i.priority, excluded.priority),
    deadline_at = least(i.deadline_at, excluded.deadline_at),
    etag = i.etag + 1
WHERE i.kind = excluded.kind AND i.subject_id = excluded.subject_id AND i.state <> 'decided'
  AND (excluded.priority < i.priority OR excluded.deadline_at < i.deadline_at)
