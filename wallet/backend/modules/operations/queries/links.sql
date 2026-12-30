SELECT l.other_id FROM operations.link AS l WHERE l.item_id = $1
UNION SELECT l.item_id FROM operations.link AS l WHERE l.other_id = $1
LIMIT 200
