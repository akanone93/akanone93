SELECT COALESCE((SELECT v.version FROM message.preference_version AS v WHERE v.party_id = $1), 0),
    (SELECT CASE WHEN e.confirmed_at IS NULL THEN 'unconfirmed' ELSE 'confirmed' END
        FROM message.email_state AS e WHERE e.party_id = $1)
LIMIT 1
