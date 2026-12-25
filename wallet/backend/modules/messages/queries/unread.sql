SELECT count(*) FROM message.message AS m
WHERE m.party_id = $1 AND m.removed_at IS NULL AND m.read_at IS NULL
LIMIT 1
