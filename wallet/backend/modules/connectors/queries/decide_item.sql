UPDATE connector.open_item SET state = 'decided', decision = $2, reason_code = $3,
    decided_by = $4, decided_at = $5, wait_until = $6
WHERE id = $1 AND state = 'open'
