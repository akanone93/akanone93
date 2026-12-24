UPDATE connector.registration SET use = $2 WHERE connector_id = $1 AND use <> $2
