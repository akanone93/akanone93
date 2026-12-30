WITH done AS MATERIALIZED (
    SELECT connector.claim($1, $2, $3) AS answer
)
SELECT d.answer FROM done AS d
