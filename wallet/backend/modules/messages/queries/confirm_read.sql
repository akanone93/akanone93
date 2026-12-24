WITH done AS MATERIALIZED (SELECT message.confirm_read($1, $2, $3) AS word)
SELECT d.word FROM done AS d
