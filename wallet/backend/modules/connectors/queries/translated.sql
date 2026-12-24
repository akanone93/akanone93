WITH done AS MATERIALIZED (
    SELECT t.reason, t.first FROM connector.translated($1, $2, $3::text::date) AS t
)
SELECT d.reason, d.first FROM done AS d
