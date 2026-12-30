UPDATE connector.inbound SET next_attempt_at = $2
WHERE id = $1 AND state IN ('stored', 'waiting')
