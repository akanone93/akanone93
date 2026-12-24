INSERT INTO operations.action (id, action, subject_id, party_id, view_id, item_id, class,
    preparer, key, reason, change_id, subject_mark, content_mark)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
ON CONFLICT (preparer, key) DO NOTHING
