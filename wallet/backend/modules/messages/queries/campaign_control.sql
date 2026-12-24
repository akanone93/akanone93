WITH done AS MATERIALIZED (SELECT message.campaign_control($1, $2, $3) AS word)
SELECT d.word FROM done AS d
