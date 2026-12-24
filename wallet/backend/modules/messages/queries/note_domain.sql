INSERT INTO message.sender_domain (provider, passed) VALUES ($1, $2)
ON CONFLICT (provider) DO UPDATE SET passed = $2, checked_at = transaction_timestamp()
