UPDATE operations.adjustment SET
    first_approver = CASE WHEN state = 'prepared' THEN $2 ELSE first_approver END,
    second_approver = CASE WHEN state = 'second_approved' THEN $2 END,
    state = 'approved'
WHERE id = $1 AND state = $3 AND (state = 'prepared' OR first_approver <> $2)
