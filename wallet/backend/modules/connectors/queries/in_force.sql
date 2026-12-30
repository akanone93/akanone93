UPDATE connector.registration AS r SET cause_id = r.cause_id WHERE r.connector_id = $1
RETURNING r.use, r.version || ' ' || encode(r.build_id, 'hex') || ' '
    || coalesce(r.behaviour_hash, '')
