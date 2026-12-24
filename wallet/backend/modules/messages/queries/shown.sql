WITH done AS MATERIALIZED (SELECT message.shown($1, $2) AS word)
SELECT d.word FROM done AS d
