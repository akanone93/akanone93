WITH done AS MATERIALIZED (
    SELECT connector.place_file($1, $2) AS answer
)
SELECT d.answer FROM done AS d
