SELECT a.id, a.sealed, a.must_acknowledge FROM operations.announcement AS a
WHERE a.end_at > transaction_timestamp() AND a.start_at <= transaction_timestamp()
    AND $1 = ANY (a.audience)
ORDER BY a.end_at, a.id
LIMIT 20
