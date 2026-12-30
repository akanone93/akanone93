SELECT jsonb_build_object('use', r.use, 'state', h.state, 'program', r.program,
    'version', r.version, 'document_id', r.document_id,
    'kind', o.kind, 'main', o.main, 'enquiry', o.enquiry, 'consent', o.consent,
    'purposes', o.purposes, 'per_minute', o.per_minute, 'amounts', o.amounts,
    'timeout_ms', o.timeout_ms, 'not_found_after_ms', o.not_found_after_ms,
    'kept_for_ms', o.kept_for_ms, 'model_checked_on', r.rules -> 'model' ->> 'checked_on',
    'recovered', (SELECT connector.ms(max(p.since)) FROM connector.breaker AS p
        WHERE p.connector_id = r.connector_id AND p.state = 'passing' AND NOT starts_with(p.operation, 'target:')),
    'stopped', EXISTS (SELECT 1 FROM connector.stop AS s
        WHERE s.scope IN ('cell', 'part:connector', 'connector:' || r.connector_id)
            AND (s.until IS NULL OR s.until > transaction_timestamp())),
    'blocked', EXISTS (SELECT 1 FROM connector.breaker AS b
        WHERE b.connector_id = r.connector_id AND b.state <> 'passing'
            AND (b.operation = $2 OR EXISTS (SELECT 1 FROM connector.operation AS m
                WHERE m.connector_id = b.connector_id AND m.name = b.operation AND m.main))))::text
FROM connector.registration AS r
JOIN connector.health AS h USING (connector_id)
LEFT JOIN connector.operation AS o ON o.connector_id = r.connector_id AND o.name = $2
WHERE r.connector_id = $1
LIMIT 1
