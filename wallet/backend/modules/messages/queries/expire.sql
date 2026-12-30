WITH done AS MATERIALIZED (SELECT message.expire() AS ended)
SELECT d.ended FROM done AS d
