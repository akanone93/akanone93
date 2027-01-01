SELECT movement_type, definition_version, party, source, destination, destination_party,
    currency, amount, received, total, fee, tax, expires_ms, approval_level,
    created_ms
FROM movement.quote WHERE id = $1
LIMIT 1
