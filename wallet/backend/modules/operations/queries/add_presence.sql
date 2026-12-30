INSERT INTO operations.presence (view_id, method) VALUES ($1, $2)
ON CONFLICT (view_id) DO NOTHING RETURNING (extract(epoch FROM at) * 1000)::bigint
