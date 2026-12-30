SELECT decision_id, body FROM risk.report
WHERE NOT accepted ORDER BY decision_id LIMIT $1
