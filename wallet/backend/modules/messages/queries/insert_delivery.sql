INSERT INTO message.delivery (message_id, channel, number, try, fallback, due_at, expires_at)
VALUES ($1, $2, 1, 0, $3,
    transaction_timestamp() + make_interval(secs => $4::bigint),
    transaction_timestamp() + make_interval(secs => $5::bigint))
