UPDATE operations.adjustment SET state = $2, ended_by = $3
WHERE id = $1 AND (state = 'prepared' OR (state = 'second_approved' AND $2 = 'rejected'))
