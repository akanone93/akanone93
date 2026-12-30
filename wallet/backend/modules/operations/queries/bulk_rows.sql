SELECT r.line, r.subject_id, r.party_id FROM operations.bulk_row AS r WHERE r.bulk_id = $1 ORDER BY r.line LIMIT 100000
