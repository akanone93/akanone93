SELECT d.reference, d.hash, d.valid_from, d.valid_until, d.opened_at, d.confirmed_at
FROM message.document AS d WHERE d.message_id = $1 ORDER BY d.number LIMIT 1
