SELECT e.id, e.owner, e.kind, e.row_count, e.state = 'ready' AND e.expires_at > transaction_timestamp(),
    (extract(epoch FROM e.expires_at) * 1000)::bigint FROM operations.export AS e WHERE (e.owner = $1 OR $2) AND e.id > $3 ORDER BY e.id LIMIT 50
