UPDATE message.preference_version SET version = version + 1
WHERE party_id = $1 AND version = $2
RETURNING version
