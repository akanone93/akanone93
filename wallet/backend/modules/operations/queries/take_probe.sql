INSERT INTO operations.probe (minute)
VALUES (floor(extract(epoch FROM transaction_timestamp()) / 60)::bigint)
ON CONFLICT DO NOTHING
RETURNING minute
