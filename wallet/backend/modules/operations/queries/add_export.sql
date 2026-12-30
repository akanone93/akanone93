INSERT INTO operations.export (id, owner, kind, row_count, sealed, digest, size, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, transaction_timestamp() + make_interval(secs => $8::bigint))
RETURNING (extract(epoch FROM expires_at) * 1000)::bigint
