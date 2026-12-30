UPDATE connector.file SET next_line = $3 WHERE id = $1 AND next_line = $2 AND state = 'processing'
