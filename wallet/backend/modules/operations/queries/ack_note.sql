UPDATE operations.shift_note SET acknowledged_by = $2 WHERE id = $1 AND acknowledged_by IS NULL
