SELECT c.id FROM connector.call AS c
WHERE c.state = 'waiting' AND c.next_attempt_at <= $1
ORDER BY c.next_attempt_at
LIMIT $2
