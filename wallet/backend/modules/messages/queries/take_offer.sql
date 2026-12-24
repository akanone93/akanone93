WITH done AS MATERIALIZED (SELECT message.take_offer($1, (timestamp 'epoch' + make_interval(secs => $2::bigint))::date, $3, $4) AS word)
SELECT d.word FROM done AS d
