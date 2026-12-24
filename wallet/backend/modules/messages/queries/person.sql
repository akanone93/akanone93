SELECT (SELECT p.channels FROM message.preference AS p WHERE p.party_id = $1 AND p.topic = $2),
    COALESCE((SELECT p.marketing_on FROM message.preference AS p
        WHERE p.party_id = $1 AND p.topic = $2), true),
    COALESCE((SELECT p.lock_screen_detail FROM message.preference AS p
        WHERE p.party_id = $1 AND p.topic = $2), false),
    EXISTS (SELECT FROM message.email_state AS e
        WHERE e.party_id = $1 AND e.confirmed_at IS NOT NULL),
    a.device_id, a.token,
    COALESCE((SELECT s.minor FROM message.sms_spend AS s
        WHERE s.month = date_trunc('month', transaction_timestamp() AT TIME ZONE 'UTC')::date), 0)
FROM (SELECT 1) AS one
LEFT JOIN LATERAL (SELECT p.device_id, p.token FROM message.push_address AS p
    WHERE p.party_id = $1 ORDER BY p.at DESC, p.device_id LIMIT 1) AS a ON true
LIMIT 1
