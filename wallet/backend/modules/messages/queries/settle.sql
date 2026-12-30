WITH done AS MATERIALIZED (SELECT message.settle($1) AS word)
SELECT d.word FROM done AS d
