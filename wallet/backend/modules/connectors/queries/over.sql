SELECT c.id FROM connector.call AS c
WHERE ((c.finished_at IS NOT NULL AND c.handed_over_at IS NULL)
        OR (c.contradiction IS NOT NULL AND NOT c.contradiction_told))
    AND c.next_attempt_at <= $1
ORDER BY c.next_attempt_at
LIMIT $2
