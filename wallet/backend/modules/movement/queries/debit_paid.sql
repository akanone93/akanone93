SELECT true FROM movement.quote_debit AS q
JOIN movement.debit_used AS u ON u.reference = q.reference
WHERE q.quote_id = $1 LIMIT 1
