SELECT m.party_id, m.topic, m.closure FROM message.message AS m
WHERE m.id = ANY($1) ORDER BY m.id FOR UPDATE
