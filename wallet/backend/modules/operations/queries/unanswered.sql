SELECT id FROM operations.action
WHERE state = 'sent' AND sent_at < transaction_timestamp() - make_interval(secs => $1::bigint)
ORDER BY sent_at
LIMIT 100
