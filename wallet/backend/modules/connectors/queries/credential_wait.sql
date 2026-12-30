SELECT h.connector_id FROM connector.health AS h
WHERE h.connector_id = $1 AND h.reason = 'credential' AND h.checked_at > $2
LIMIT 1
