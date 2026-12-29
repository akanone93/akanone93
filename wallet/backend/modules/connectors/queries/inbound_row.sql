SELECT c.connector_id, c.name, c.callback_ref, c.raw_hash, c.owner, c.call_id,
    c.sealed, connector.ms(c.received_at)
FROM connector.inbound AS c WHERE c.id = $1
LIMIT 1
