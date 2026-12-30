WITH done AS MATERIALIZED (SELECT movement.use_mandate($1, $2) AS answer)
SELECT d.answer FROM done AS d
