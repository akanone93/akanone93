WITH done AS MATERIALIZED (SELECT message.try_email($1, $2) AS word)
SELECT d.word FROM done AS d
