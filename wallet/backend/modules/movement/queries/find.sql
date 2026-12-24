SELECT reference, movement_type, definition_version, state, reason, party, device, source,
    destination, destination_party, currency, amount, received, total, fee, tax
FROM movement.movement WHERE id = $1
