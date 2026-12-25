UPDATE connector.inbound SET state = 'dismissed', sealed = NULL WHERE id = $1 AND state = 'unmatched'
