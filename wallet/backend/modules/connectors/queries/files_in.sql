SELECT f.id FROM connector.file AS f
WHERE f.state = $1 AND ($1 <> 'processing'
    -- Held callbacks and stop orders hold the hand-over of files too (§4.4).
    OR NOT EXISTS (SELECT 1 FROM connector.health AS h WHERE h.connector_id = f.connector_id
            AND h.hold_callbacks)
        AND NOT EXISTS (SELECT 1 FROM connector.stop AS s WHERE s.scope IN ('cell',
                'part:connector', 'connector:' || f.connector_id)
            AND (s.until IS NULL OR s.until > transaction_timestamp())))
ORDER BY f.connector_id, f.kind, f.file_number
LIMIT $2
