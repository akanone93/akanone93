WITH done AS MATERIALIZED (SELECT operations.keep_answer($1, $2, $3, $4, $5) AS outcome)
SELECT d.outcome FROM done AS d
