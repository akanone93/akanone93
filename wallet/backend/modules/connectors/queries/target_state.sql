SELECT t.connector_id, t.owner, t.state, t.version,
    EXISTS (SELECT 1 FROM connector.breaker AS b WHERE b.connector_id = t.connector_id
        AND b.operation = 'target:' || t.target_ref AND b.state <> 'passing'),
    (SELECT connector.ms(p.since) FROM connector.breaker AS p
        WHERE p.connector_id = t.connector_id AND p.operation = 'target:' || t.target_ref
            AND p.state = 'passing')
FROM connector.target AS t
WHERE t.target_ref = $1
LIMIT 1
