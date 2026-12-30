UPDATE connector.health SET good = good WHERE connector_id = $1
RETURNING state, reason, good, bad, subject
