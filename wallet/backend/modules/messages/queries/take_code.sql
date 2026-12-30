WITH done AS MATERIALIZED (SELECT t.word, t.record, t.retry_at FROM message.take_code($1, $2, $3, $4, $5, $6) AS t)
SELECT d.word, d.record, d.retry_at FROM done AS d
