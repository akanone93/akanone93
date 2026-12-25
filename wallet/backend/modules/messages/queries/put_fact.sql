INSERT INTO message.party_fact (party_id, standing, sms, email) VALUES ($1, $2, $3, $4)
ON CONFLICT (party_id) DO UPDATE SET standing = $2, sms = $3, email = $4
