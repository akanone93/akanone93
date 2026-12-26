WITH done AS MATERIALIZED (SELECT movement.bind_mandate($1, $2, $3) AS answer)
SELECT FROM done AS d
