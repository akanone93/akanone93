WITH n AS (SELECT n.now, n.percent, n.calls, n.window_ms, n.in_row, n.pause_ms FROM jsonb_to_record($3::text::jsonb) AS n (now bigint, percent integer,
    calls bigint, window_ms bigint, in_row integer, pause_ms bigint)),
since AS (SELECT greatest(connector.at(n.now - n.window_ms), coalesce((SELECT b.since
        FROM connector.breaker AS b WHERE b.connector_id = $1 AND b.operation = $2),
        '-infinity')) AS at FROM n),
counted AS (SELECT a.failed, a.answered_at FROM connector.attempt AS a, since
    WHERE a.connector_id = $1 AND a.answered_at >= since.at
        -- The scope is an operation, or `target:` and the target of a delivery.
        AND ((a.operation = $2 AND a.target_ref IS NULL)
            OR (starts_with($2, 'target:') AND a.target_ref = substr($2, 8)))
        AND a.kind IN ('request', 'read'))
INSERT INTO connector.breaker AS b (connector_id, operation, state, since, next_probe_at,
    pause_ms)
SELECT $1, $2, 'blocking', connector.at(n.now), connector.at(n.now + n.pause_ms), n.pause_ms
FROM n
WHERE (SELECT count(*) >= n.calls AND count(*) FILTER (WHERE c.failed) * 100
        >= n.percent * count(*) FROM counted AS c)
    OR (SELECT count(*) = n.in_row AND bool_and(l.failed) FROM (SELECT c.failed FROM counted AS c
        ORDER BY c.answered_at DESC LIMIT n.in_row) AS l)
ON CONFLICT (connector_id, operation) DO UPDATE SET state = 'blocking', since = EXCLUDED.since,
    next_probe_at = EXCLUDED.next_probe_at, pause_ms = EXCLUDED.pause_ms, good = 0
    WHERE b.state = 'passing'
RETURNING true
