WITH r AS (
    SELECT a.seq, a.at, a.previous_hash,
        a.hash IS DISTINCT FROM operations.audit_digest(a) AS altered,
        lag(a.seq) OVER (ORDER BY a.seq) AS before_seq,
        lag(a.hash) OVER (ORDER BY a.seq) AS before_hash
    FROM operations.audit AS a WHERE a.seq BETWEEN $1::bigint - 1 AND $2::bigint
)
SELECT count(*) FILTER (WHERE r.seq <= $3::bigint),
    (extract(epoch FROM min(r.at) FILTER (WHERE r.altered
        OR (r.seq = 1 AND r.previous_hash <> decode('', 'hex'))
        OR (r.seq > 1 AND (r.before_seq IS DISTINCT FROM r.seq - 1
            OR r.before_hash IS DISTINCT FROM r.previous_hash)))) * 1000)::bigint
FROM r WHERE r.seq >= $1::bigint
LIMIT 1
