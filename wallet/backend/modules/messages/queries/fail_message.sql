UPDATE message.message SET state = 'failed' WHERE id = $1 AND state = 'queued'
