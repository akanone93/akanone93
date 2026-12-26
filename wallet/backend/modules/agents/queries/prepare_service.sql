WITH done AS MATERIALIZED (SELECT f AS got FROM agents.prepare_service($1::text::jsonb, $2) AS f)
SELECT d.got FROM done AS d
