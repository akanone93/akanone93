UPDATE connector.file SET state = 'processed', processed_at = $2, sealed = NULL
WHERE id = $1 AND state = 'processing' AND next_line = line_count + 1
