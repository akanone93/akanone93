WITH done AS MATERIALIZED (SELECT k.outcome, k.first_answer
    FROM operations.take_key($1, $2, $3, $4) AS k)
SELECT d.outcome, d.first_answer FROM done AS d
