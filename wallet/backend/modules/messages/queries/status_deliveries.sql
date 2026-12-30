SELECT d.message_id, d.channel, d.number, d.provider, d.provider_ref, d.state, d.reason,
    d.handed_over_at, d.delivered_at
FROM message.delivery AS d WHERE d.message_id = ANY($1)
ORDER BY d.message_id, d.channel, d.number LIMIT 2000
