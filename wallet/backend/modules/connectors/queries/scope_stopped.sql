SELECT s.number FROM connector.stop AS s
WHERE s.scope = $1 AND (s.until IS NULL OR s.until > transaction_timestamp())
LIMIT 1
