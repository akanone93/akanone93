UPDATE operations.bulk SET state = 'approved', approver = $2 WHERE id = $1 AND state = 'prepared'
