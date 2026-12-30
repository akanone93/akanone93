INSERT INTO message.delivery (message_id, channel, number, try, resend, resend_key, due_at,
    expires_at)
SELECT $1, $2, COALESCE(max(d.number), 0) + 1, 0, true, $3, transaction_timestamp(),
    transaction_timestamp() + make_interval(secs => $4::bigint)
FROM message.delivery AS d WHERE d.message_id = $1 AND d.channel = $2
RETURNING number
