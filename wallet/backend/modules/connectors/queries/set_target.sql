UPDATE connector.target SET state = $2,
    tested_at = CASE WHEN $2 = 'active' THEN $3 ELSE tested_at END
-- Only the row that was tested or ordered to be removed: a change in between is not proven.
WHERE target_ref = $1 AND state <> 'removed' AND cause_id = $4
