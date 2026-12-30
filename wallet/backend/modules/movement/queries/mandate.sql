SELECT d.party, d.owner, d.destination, d.currency, d.most, d.rhythm, d.state, d.last_execution,
    c.person
FROM movement.mandate AS d LEFT JOIN movement.mandate_company AS c ON c.mandate_id = d.id
WHERE d.id = $1
LIMIT 1
