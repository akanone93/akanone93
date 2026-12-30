INSERT INTO message.withheld (origin, party_id, template_key, reason)
VALUES ($1, $2, $3, $4)
ON CONFLICT (origin, party_id, template_key) DO NOTHING
