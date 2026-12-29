SELECT b.operation FROM connector.breaker AS b
JOIN connector.operation AS o ON o.connector_id = b.connector_id AND o.name = b.operation
WHERE b.connector_id = $1 AND o.main AND b.state <> 'passing'
LIMIT 1
