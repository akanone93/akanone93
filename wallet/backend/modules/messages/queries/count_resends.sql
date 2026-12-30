SELECT count(*) FROM message.delivery AS d
WHERE d.message_id = $1 AND d.resend
    AND COALESCE(d.handed_over_at, d.due_at) > transaction_timestamp() - interval '1 day'
LIMIT 1
