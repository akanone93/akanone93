INSERT INTO operations.amount_entry (id, adjustment_id, person_id, currency, amount, tries_max,
    equal)
VALUES ($1, $2, $3, $4, $5, $6, false)
RETURNING equal
