WITH done AS MATERIALIZED (
    SELECT pg_advisory_xact_lock(7363, hashtext($1 || ' ' || $2))::text AS answer
)
SELECT d.answer FROM done AS d
