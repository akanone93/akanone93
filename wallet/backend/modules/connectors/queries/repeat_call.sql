UPDATE connector.call SET handed_over_at = NULL, hand_overs = 0, next_attempt_at = $2
WHERE id = $1 AND finished_at IS NOT NULL
