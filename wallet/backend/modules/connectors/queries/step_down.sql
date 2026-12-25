UPDATE connector.credential SET state = 'previous'
WHERE connector_id = $1 AND name = $2 AND state = 'current' AND fingerprint <> $3
