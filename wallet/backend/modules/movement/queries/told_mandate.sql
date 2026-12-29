WITH done AS MATERIALIZED (SELECT movement.told_mandate($1) AS answer)
SELECT FROM done AS d
