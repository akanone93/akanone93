SELECT w.calls, w.callbacks, w.files,
    r.use = 'draining' AND r.draining_since > $2
FROM connector.registration AS r, connector.open_work(r.connector_id) AS w
WHERE r.connector_id = $1
LIMIT 1
