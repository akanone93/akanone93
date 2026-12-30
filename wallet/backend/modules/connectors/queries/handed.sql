UPDATE connector.call AS c SET
    handed_over_at = CASE WHEN $2 THEN coalesce(c.handed_over_at, $3) ELSE c.handed_over_at END,
    contradiction_told = c.contradiction_told OR ($2 AND $5),
    hand_overs = c.hand_overs + 1,
    next_attempt_at = $4
WHERE c.id = $1
