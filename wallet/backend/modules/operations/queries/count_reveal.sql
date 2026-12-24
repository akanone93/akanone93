INSERT INTO operations.reveal (id, view_id, person_id, field, reason, hourly_max, at)
VALUES ($1, $2, $3, $4, $5, $6, transaction_timestamp())
