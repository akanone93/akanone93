SELECT c.id FROM connector.call AS c
WHERE (c.instruction_id = $2 OR c.permit_id = $3) AND c.id <> $1
LIMIT 1
