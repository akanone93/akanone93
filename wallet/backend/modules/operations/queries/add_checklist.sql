INSERT INTO operations.checklist (role, business_date, signer, points, results)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (role, business_date) DO NOTHING
RETURNING (extract(epoch FROM signed_at) * 1000)::bigint
