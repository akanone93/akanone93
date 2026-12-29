WITH done AS MATERIALIZED (SELECT movement.put_quote($1, $2, $3, $4, $5, $6) AS answer)
SELECT FROM done AS d
