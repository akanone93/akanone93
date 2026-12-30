SELECT r.line, r.result FROM operations.bulk_row AS r WHERE r.bulk_id = $1 ORDER BY r.line LIMIT 1000
