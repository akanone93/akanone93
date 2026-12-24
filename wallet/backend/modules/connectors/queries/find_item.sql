SELECT i.connector_id, i.kind, i.state, i.subject_ref FROM connector.open_item AS i
WHERE i.id = $1
LIMIT 1
