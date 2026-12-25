SELECT r.connector_id, connector.status_json(r.connector_id) FROM connector.registration AS r
WHERE ($1::text IS NULL OR r.types @> ARRAY[$1]::text[])
    AND ($2::text IS NULL OR r.connector_id > $2)
ORDER BY r.connector_id
LIMIT $3
