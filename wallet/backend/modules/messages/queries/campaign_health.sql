WITH done AS MATERIALIZED (SELECT message.campaign_health($1, $2) AS word)
SELECT d.word FROM done AS d
