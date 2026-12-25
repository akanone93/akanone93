SELECT e.id, e.owner, e.kind, e.row_count, e.state = 'ready' AND e.expires_at > transaction_timestamp(),
    (extract(epoch FROM e.expires_at) * 1000)::bigint, e.sealed, e.digest, e.size FROM operations.export AS e WHERE e.id = $1 LIMIT 1
