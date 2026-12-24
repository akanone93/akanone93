SELECT r.connector_id,
    coalesce(r.rules -> 'sender_addresses' ? $2, false),
    EXISTS (SELECT 1 FROM connector.block AS b WHERE b.connector_id = r.connector_id
        AND b.sender_address = $2 AND b.until > $3)
FROM connector.registration AS r
WHERE r.callback_path = $1 AND r.use IN ('active', 'draining')
LIMIT 1
