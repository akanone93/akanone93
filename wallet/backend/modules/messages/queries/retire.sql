UPDATE message.message SET sealed = '', removed_at = transaction_timestamp()
WHERE id IN (SELECT m.id FROM message.message AS m
    WHERE m.removed_at IS NULL
        AND m.created_at < transaction_timestamp() - make_interval(secs => $1::bigint)
    ORDER BY m.created_at LIMIT 500)
