SELECT m.id, m.party_id, m.template_key, m.topic, m.state, m.read_at
FROM message.message AS m
WHERE m.party_id = COALESCE($1, (SELECT o.party_id FROM message.message AS o WHERE o.id = $2))
    AND ($2::uuid IS NULL OR m.id = $2) AND m.id < $3
ORDER BY m.id DESC LIMIT $4
