SELECT n.rule, q.expires_ms, n.set_by
FROM movement.quote AS q JOIN movement.need AS n ON n.quote_id = q.id WHERE q.id = $1
