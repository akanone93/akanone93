UPDATE connector.call SET contradiction_told = false, next_attempt_at = $2 WHERE id = $1 AND contradiction IS NOT NULL
