SELECT jsonb_build_object('use', r.use, 'state', h.state, 'program', r.program,
    'version', r.version, 'document_id', r.document_id,
    'kind', o.kind, 'main', o.main, 'enquiry', o.enquiry, 'consent', o.consent,
    'purposes', o.purposes, 'per_minute', o.per_minute, 'amounts', o.amounts,
    'timeout_ms', o.timeout_ms, 'not_found_after_ms', o.not_found_after_ms,
    'kept_for_ms', o.kept_for_ms)::text
FROM connector.registration AS r
JOIN connector.health AS h USING (connector_id)
LEFT JOIN connector.operation AS o ON o.connector_id = r.connector_id AND o.name = $2
WHERE r.connector_id = $1
LIMIT 1
