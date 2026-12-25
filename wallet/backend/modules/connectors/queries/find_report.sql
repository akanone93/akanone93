SELECT c.report::text FROM connector.conformance_report AS c WHERE c.id = $1
LIMIT 1
