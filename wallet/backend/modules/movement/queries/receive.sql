WITH done AS MATERIALIZED (SELECT outcome, movement_id, duplicate_ms
FROM movement.receive($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16))
SELECT d.outcome, d.movement_id, d.duplicate_ms FROM done AS d
