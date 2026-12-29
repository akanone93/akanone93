SELECT c.id FROM connector.call AS c
WHERE c.finished_at IS NOT NULL AND c.handed_over_at IS NULL AND c.finished_at <= $1
ORDER BY c.finished_at
LIMIT $2
