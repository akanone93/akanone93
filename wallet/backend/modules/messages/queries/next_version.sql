INSERT INTO message.preference_version AS v (party_id, version)
SELECT $1, 1 WHERE $2::bigint = 0
ON CONFLICT (party_id) DO UPDATE SET version = v.version + 1 WHERE v.version = $2
RETURNING version
