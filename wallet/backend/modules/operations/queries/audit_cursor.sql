SELECT a.seq FROM operations.audit AS a WHERE a.id = $1 AND a.restriction = ANY($2)
LIMIT 1
