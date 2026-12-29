SELECT a.masked::text FROM connector.attempt AS a
WHERE a.call_id = $1 AND a.kind = $2 AND a.number = $3
LIMIT 1
