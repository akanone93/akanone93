WITH done AS MATERIALIZED (SELECT message.outcome($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) AS word)
SELECT d.word FROM done AS d
