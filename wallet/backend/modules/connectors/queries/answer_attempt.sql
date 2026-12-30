UPDATE connector.attempt SET answered_at = connector.at($4), class = $5, detail = $6,
    failed = $7
WHERE call_id = $1 AND kind = $2 AND number = $3
