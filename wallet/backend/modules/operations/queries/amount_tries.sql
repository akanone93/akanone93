SELECT count(*) FROM operations.amount_entry AS e WHERE e.adjustment_id = $1 AND e.person_id = $2
LIMIT 1
