UPDATE operations.bulk_row SET result = $3 WHERE bulk_id = $1 AND line = $2 AND result = 'pending'
