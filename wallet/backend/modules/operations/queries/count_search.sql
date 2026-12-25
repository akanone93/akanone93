INSERT INTO operations.search (id, person_id, kind, daily_max, at)
VALUES ($1, $2, $3, $4, transaction_timestamp())
