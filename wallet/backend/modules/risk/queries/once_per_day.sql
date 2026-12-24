WITH done AS MATERIALIZED (SELECT risk.once_per_day($1, $2) AS n)
SELECT d.n FROM done AS d
