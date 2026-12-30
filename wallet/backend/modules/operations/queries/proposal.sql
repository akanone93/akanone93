SELECT i.proposal, i.proposed_by, i.change_id FROM operations.item AS i WHERE i.id = $1
LIMIT 1
