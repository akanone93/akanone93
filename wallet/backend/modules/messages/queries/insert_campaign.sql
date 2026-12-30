INSERT INTO message.campaign (id, template_key, criteria, release, rate, start_at, unit_cost,
    currency, created_by)
VALUES ($1, $2, $3::text::jsonb, $4, $5, $6, $7, $8, $9)
