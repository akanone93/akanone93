UPDATE operations.item SET state = 'new', claimed_by = NULL, claimed_at = NULL,
    last_activity_at = NULL, etag = etag + 1
WHERE state = 'claimed'
  AND last_activity_at < transaction_timestamp() - make_interval(secs => $1::bigint)
