SELECT coalesce(r.rules -> 'files', '[]')::text,
    -- Fetching is a reading: not while closed, paused or stopped (§4.4).
    h.state IN ('healthy', 'degraded') AND NOT EXISTS (SELECT 1 FROM connector.stop AS s
        WHERE s.scope IN ('cell', 'part:connector', 'connector:' || r.connector_id)
            AND (s.until IS NULL OR s.until > transaction_timestamp()))
FROM connector.registration AS r
JOIN connector.health AS h ON h.connector_id = r.connector_id
WHERE r.connector_id = $1 AND r.use IN ('active', 'draining')
LIMIT 1
