SELECT r.connector_id FROM connector.registration AS r
WHERE r.use <> 'retired' AND ($1 IN ('cell', 'part:connector') OR starts_with($1, 'exit:')
    OR $1 = 'connector:' || r.connector_id)
ORDER BY r.connector_id
LIMIT 1000
