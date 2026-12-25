SELECT c.id, c.report::text FROM connector.conformance_report AS c
WHERE c.passed AND c.version = $1 AND c.build_id = $2 AND c.behaviour_hash = $3
    AND c.connector_name = $4 AND c.report -> 'types' @> to_jsonb($5::text[])
    AND to_jsonb($5::text[]) @> (c.report -> 'types')
ORDER BY c.finished_at DESC
LIMIT 1
