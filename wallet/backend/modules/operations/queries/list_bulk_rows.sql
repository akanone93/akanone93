SELECT b.id, b.preparer, b.action, b.class, b.row_count, b.change_id, b.state,
    (SELECT count(*) FROM operations.bulk_row AS r WHERE r.bulk_id = b.id AND r.result = 'done'),
    (SELECT count(*) FROM operations.bulk_row AS r WHERE r.bulk_id = b.id AND r.result LIKE 'WLT-%') FROM operations.bulk AS b WHERE b.id > $1 ORDER BY b.id LIMIT 50
