SELECT d.hash, d.valid_from, d.valid_until
FROM message.document AS d JOIN message.message AS m ON m.id = d.message_id
WHERE d.message_id = $1 AND d.reference = $2 AND m.removed_at IS NULL
    AND ($3::uuid IS NULL OR m.party_id = $3)
LIMIT 1
