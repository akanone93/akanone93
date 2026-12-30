WITH done AS MATERIALIZED (SELECT t.campaign_id, t.party_id, t.template_key, t.release
    FROM message.campaign_take($1) AS t)
SELECT d.campaign_id, d.party_id, d.template_key, d.release FROM done AS d
