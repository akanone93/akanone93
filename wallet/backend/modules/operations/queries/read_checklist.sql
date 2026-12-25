SELECT c.points, c.results FROM operations.checklist AS c WHERE c.role = $1 AND c.business_date = $2 LIMIT 1
