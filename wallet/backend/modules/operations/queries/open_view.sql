INSERT INTO operations.view AS v (id, person_id, party_id, role_code, reason, subject_id,
    opened_at, expires_at, shown, restriction)
VALUES ($1, $2, $3, $4, $5, $6, transaction_timestamp(),
    transaction_timestamp() + make_interval(secs => $7::bigint), $8, $9)
RETURNING (extract(epoch FROM v.opened_at) * 1000)::bigint, (extract(epoch FROM v.expires_at) * 1000)::bigint
