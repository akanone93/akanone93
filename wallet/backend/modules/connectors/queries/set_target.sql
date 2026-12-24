UPDATE connector.target SET state = $2,
    tested_at = CASE WHEN $2 = 'active' THEN $3 ELSE tested_at END
WHERE target_ref = $1 AND state <> 'removed'
