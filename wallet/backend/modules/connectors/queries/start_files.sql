WITH done AS MATERIALIZED (
    SELECT connector.start_files() AS answer
)
SELECT d.answer FROM done AS d
