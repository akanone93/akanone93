SELECT operations.related($1, $2, $4) OR operations.related($1, $3, $4)
LIMIT 1
