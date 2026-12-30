SELECT i.kind, i.reason_code FROM operations.item AS i
WHERE i.id = $1 AND i.party_id = $2 AND i.state <> 'decided'
LIMIT 1
