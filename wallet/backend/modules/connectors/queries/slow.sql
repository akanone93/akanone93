SELECT true
FROM connector.operation AS o CROSS JOIN LATERAL (
    SELECT a.answered_at - a.sent_at AS took FROM connector.attempt AS a
    WHERE a.connector_id = o.connector_id AND a.operation = o.name AND a.answered_at IS NOT NULL
        AND a.target_ref IS NULL
        AND a.kind IN ('request', 'read')
    ORDER BY a.answered_at DESC LIMIT 100) AS l
WHERE o.connector_id = $1
GROUP BY o.name, o.expected_ms
HAVING count(*) = 100 AND percentile_disc(0.95) WITHIN GROUP (ORDER BY l.took)
    > make_interval(secs => o.expected_ms * 2 / 1000.0)
LIMIT 1
