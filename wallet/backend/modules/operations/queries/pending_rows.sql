SELECT r.line, r.subject_id, r.party_id FROM operations.bulk_row AS r WHERE r.bulk_id = $1 AND r.result = 'pending' ORDER BY r.line LIMIT 500
