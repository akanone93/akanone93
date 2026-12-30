WITH done AS MATERIALIZED (SELECT connector.release_key($1, $2, $3) AS outcome)
SELECT d.outcome FROM done AS d
