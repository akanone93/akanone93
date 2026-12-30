SELECT c.note_id FROM operations.comment AS c WHERE c.item_id = $1
ORDER BY c.at, c.note_id
LIMIT 200
