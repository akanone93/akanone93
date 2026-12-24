WITH done AS MATERIALIZED (SELECT r.message_id, r.channel, r.word FROM message.receipt($1, $2, $3, $4, $5, $6) AS r)
SELECT d.message_id, d.channel, d.word FROM done AS d
