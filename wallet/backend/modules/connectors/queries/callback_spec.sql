SELECT c ->> 'owner', (c ->> 'result')::boolean
FROM connector.registration AS r, jsonb_array_elements(r.rules -> 'callbacks') AS c
WHERE r.connector_id = $1 AND c ->> 'name' = $2
LIMIT 1
