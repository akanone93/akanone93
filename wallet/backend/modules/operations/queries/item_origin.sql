SELECT i.kind, i.subject_id, i.party_id FROM operations.item AS i WHERE i.id = $1
LIMIT 1
