UPDATE message.code_send SET state = $2 WHERE key = $1 AND state = 'open'
