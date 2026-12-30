INSERT INTO operations.announcement (id, audience, sealed, start_at, end_at, must_acknowledge,
    author)
VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), to_timestamp($5::bigint / 1000.0), $6, $7)
