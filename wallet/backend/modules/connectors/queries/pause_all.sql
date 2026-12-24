UPDATE connector.health SET state = 'paused', reason = 'restored', hold_callbacks = true,
    since = $1, changed_by = 'system', good = 0, bad = 0
