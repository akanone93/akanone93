INSERT INTO operations.link (item_id, other_id) VALUES ($1, $2)
ON CONFLICT (item_id, other_id) DO NOTHING
