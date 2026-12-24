WITH done AS MATERIALIZED (SELECT risk.expire_key($1, $2, $3) AS n)
SELECT 1 FROM done
