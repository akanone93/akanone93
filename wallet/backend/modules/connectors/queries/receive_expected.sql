UPDATE connector.file SET state = 'received', name = $3, sha256 = $4, sealed = $5,
    received_at = $6, size = $7
WHERE connector_id = $1 AND kind = $2 AND state IN ('expected', 'missing')
    AND id = (SELECT e.id FROM connector.file AS e WHERE e.connector_id = $1 AND e.kind = $2
        AND e.state IN ('expected', 'missing') ORDER BY e.day LIMIT 1 FOR UPDATE)
RETURNING id
