WITH done AS MATERIALIZED (SELECT connector.read_brought($1, $2) AS word)
SELECT d.word FROM done AS d
