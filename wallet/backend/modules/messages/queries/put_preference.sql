INSERT INTO message.preference (party_id, topic, channels, marketing_on, lock_screen_detail)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (party_id, topic) DO UPDATE SET channels = $3, marketing_on = $4,
    lock_screen_detail = $5
