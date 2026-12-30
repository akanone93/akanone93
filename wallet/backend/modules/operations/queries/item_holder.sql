SELECT i.state, i.claimed_by FROM operations.item AS i WHERE i.id = $1
LIMIT 1
