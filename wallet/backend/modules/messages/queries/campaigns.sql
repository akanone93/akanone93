SELECT c.id, c.template_key, c.criteria::text, c.estimate, c.unit_cost, c.currency, c.rate,
    c.start_at, c.state, c.created_by, c.approved_by, c.version
FROM message.campaign AS c
WHERE ($1::uuid IS NULL OR c.id = $1) AND c.id < $2 AND ($3::text IS NULL OR c.state = $3)
ORDER BY c.id DESC LIMIT $4
