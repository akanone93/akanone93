WITH done AS MATERIALIZED (SELECT message.campaign_approve($1, $2, $3, $4) AS word)
SELECT d.word FROM done AS d
