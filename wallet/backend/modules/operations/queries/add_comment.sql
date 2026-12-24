INSERT INTO operations.comment (item_id, note_id, author) VALUES ($1, $2, $3)
ON CONFLICT (item_id, note_id) DO NOTHING
