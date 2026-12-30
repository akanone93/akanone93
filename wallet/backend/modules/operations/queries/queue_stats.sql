SELECT i.kind,
    count(*) FILTER (WHERE i.state <> 'decided'),
    count(*) FILTER (WHERE i.state <> 'decided' AND i.deadline_at <= transaction_timestamp()),
    coalesce(extract(epoch FROM transaction_timestamp()
        - min(i.created_at) FILTER (WHERE i.state <> 'decided')), 0)::bigint,
    count(*) FILTER (WHERE i.state = 'decided'),
    coalesce(avg(extract(epoch FROM i.decided_at - i.created_at))
        FILTER (WHERE i.state = 'decided'), 0)::bigint,
    count(*) FILTER (WHERE coalesce(i.decided_at, transaction_timestamp()) > i.deadline_at)
FROM operations.item AS i
WHERE i.kind = ANY($1)
  AND (i.state <> 'decided' OR i.decided_at >= transaction_timestamp() - interval '30 days')
GROUP BY i.kind ORDER BY i.kind
LIMIT 18
