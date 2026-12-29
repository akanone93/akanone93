UPDATE agents.agent SET deposit_returned_at = transaction_timestamp(), etag = etag + 1
WHERE row_id = $1 AND state = 'terminating' AND deposit_returned_at IS NULL
