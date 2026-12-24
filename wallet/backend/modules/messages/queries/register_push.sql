WITH done AS MATERIALIZED (SELECT message.register_push($1, $2, $3, $4, $5)::text AS word)
SELECT d.word FROM done AS d
