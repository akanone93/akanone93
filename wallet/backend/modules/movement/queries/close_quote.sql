WITH done AS MATERIALIZED (SELECT movement.close_quote($1, $2) AS answer)
SELECT d.answer FROM done AS d
