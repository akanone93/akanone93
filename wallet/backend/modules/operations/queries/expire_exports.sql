UPDATE operations.export SET state = 'expired', sealed = NULL WHERE state = 'ready' AND expires_at < transaction_timestamp()
