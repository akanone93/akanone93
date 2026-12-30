WITH done AS MATERIALIZED (SELECT movement.step($1, $2, $3, $4, $5) AS answer)
SELECT d.answer FROM done AS d
