SELECT a.seq, a.hash FROM operations.audit AS a WHERE a.seq = ANY($1)
LIMIT 10001
