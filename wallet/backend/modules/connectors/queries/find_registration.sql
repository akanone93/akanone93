SELECT r.program, r.gate, r.version, r.build_id, r.digest, r.types,
    ARRAY(SELECT o.name FROM connector.operation AS o
        WHERE o.connector_id = r.connector_id ORDER BY o.name)
FROM connector.registration AS r WHERE r.connector_id = $1 LIMIT 1
