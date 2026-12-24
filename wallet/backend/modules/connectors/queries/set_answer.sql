UPDATE connector.inbound SET answer = $3 WHERE connector_id = $1 AND message_key = $2 AND answer IS NULL
