UPDATE message.message SET state = 'queued' WHERE id = $1 AND state = 'created'
