UPDATE connector.file SET state = 'sent', processed_at = $3
WHERE connector_id = $1 AND name = $2 AND direction = 'out' AND state = 'prepared'
