WITH done AS MATERIALIZED (SELECT message.push_failed($1, $2)::text AS word)
SELECT d.word FROM done AS d
