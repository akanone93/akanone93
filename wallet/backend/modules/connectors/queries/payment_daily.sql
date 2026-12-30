SELECT true FROM connector.registration AS r
WHERE r.connector_id = $1 AND r.rules ->> 'payment_files_every_day' = 'true'
LIMIT 1
