SELECT d.message_id, d.channel, d.number FROM message.delivery AS d WHERE d.resend_key = $1
LIMIT 1
