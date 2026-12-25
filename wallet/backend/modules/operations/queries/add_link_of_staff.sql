INSERT INTO operations.staff_link (id, person_id, party_id, kind, unit, from_at, until_at,
    declared_by)
VALUES ($1, $2, $3, $4, $5, to_timestamp($6::bigint / 1000.0),
    to_timestamp($7::bigint / 1000.0), $8)
