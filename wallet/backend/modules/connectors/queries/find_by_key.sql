SELECT c.id, c.operation, c.owner, encode(c.content_hash, 'hex'), c.mode, coalesce(c.target_ref, '')
FROM connector.call AS c WHERE c.connector_id = $1 AND c.request_key = $2
LIMIT 1
