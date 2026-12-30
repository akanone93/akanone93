SELECT p.topic, p.channels, p.marketing_on, p.lock_screen_detail FROM message.preference AS p
WHERE p.party_id = $1 ORDER BY p.topic LIMIT 4
