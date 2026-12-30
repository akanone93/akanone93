UPDATE operations.bulk AS b SET state = 'done' WHERE b.id = $1 AND b.state = 'approved'
    AND NOT EXISTS (SELECT FROM operations.bulk_row AS r WHERE r.bulk_id = b.id AND r.result = 'pending')
