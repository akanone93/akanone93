UPDATE operations.adjustment SET state = 'expired'
WHERE id IN (
    SELECT a.id FROM operations.adjustment AS a
    WHERE a.state IN ('prepared', 'second_approved') AND a.expires_at < transaction_timestamp()
    ORDER BY a.id LIMIT 100 FOR UPDATE SKIP LOCKED)
RETURNING id
