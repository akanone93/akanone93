SELECT m.id, m.content FROM message.message AS m
WHERE m.origin = $1 AND m.party_id = $2 AND m.template_key = $3
LIMIT 1
