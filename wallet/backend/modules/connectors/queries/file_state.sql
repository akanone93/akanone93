UPDATE connector.file SET state = $2, sealed = CASE WHEN $2 = 'dismissed' THEN NULL ELSE sealed END
WHERE id = $1 AND state = $3
