SELECT c.report = $2::text::jsonb FROM connector.conformance_report AS c WHERE c.id = $1
LIMIT 1
