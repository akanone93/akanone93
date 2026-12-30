WITH done AS MATERIALIZED (SELECT message.erase($1) AS word)
SELECT d.word FROM done AS d
