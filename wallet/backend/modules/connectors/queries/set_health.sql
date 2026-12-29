UPDATE connector.health SET
    since = CASE WHEN state = $2 THEN since ELSE $7 END,
    state = $2, reason = $3, good = $4, bad = $5, changed_by = $6, checked_at = $7,
    hold_callbacks = $8
WHERE connector_id = $1
