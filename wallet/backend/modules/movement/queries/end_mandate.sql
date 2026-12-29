WITH done AS MATERIALIZED (SELECT movement.end_mandate($1) AS answer)
SELECT d.answer FROM done AS d
