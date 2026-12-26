WITH done AS MATERIALIZED (SELECT movement.put_mandate($1, $2, $3, $4, $5, $6) AS answer)
SELECT d.answer FROM done AS d
