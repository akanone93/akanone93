SELECT b.operation, b.pause_ms, b.good FROM connector.breaker AS b
WHERE b.connector_id = $1 AND b.state <> 'passing' AND b.next_probe_at <= $2
ORDER BY b.operation
LIMIT 50
