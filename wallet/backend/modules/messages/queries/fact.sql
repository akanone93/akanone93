SELECT f.standing, f.sms, f.email FROM message.party_fact AS f WHERE f.party_id = $1
LIMIT 1
