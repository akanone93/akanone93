UPDATE connector.file SET state = $2, sealed = CASE WHEN $2 = 'dismissed' THEN NULL ELSE sealed END
WHERE id = $1 AND state = $3
    AND ($2 <> 'processing' OR NOT EXISTS (SELECT 1 FROM connector.file AS o
        WHERE o.connector_id = file.connector_id AND o.kind = file.kind AND o.state = 'processing'))
