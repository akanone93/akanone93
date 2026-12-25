INSERT INTO connector.conformance_report (id, connector_name, version, build_id,
    behaviour_hash, against, passed, finished_at, report)
SELECT $1, r ->> 'connectorName', r ->> 'version', r ->> 'buildId', r ->> 'behaviourHash',
    r ->> 'against', r ->> 'result' = 'CONNECTOR_REPORT_RESULT_PASSED', $3, r
FROM (SELECT $2::text::jsonb AS r) AS n
ON CONFLICT (id) DO NOTHING
