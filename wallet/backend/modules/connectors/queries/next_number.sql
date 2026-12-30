UPDATE connector.registration SET next_request_number = next_request_number + 1
WHERE connector_id = $1
RETURNING next_request_number - 1
