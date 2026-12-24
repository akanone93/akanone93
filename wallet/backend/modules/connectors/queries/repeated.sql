UPDATE connector.inbound SET repeats = repeats + 1 WHERE connector_id = $1 AND message_key = $2
