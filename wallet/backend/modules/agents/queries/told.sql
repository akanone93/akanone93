INSERT INTO agents.class_notice (agent_row, class_code, from_at)
SELECT n.id::bigint, n.code, 'epoch'::timestamptz + n.ms::bigint * interval '1 millisecond'
FROM unnest(string_to_array($1, ','), string_to_array($2, ','), string_to_array($3, ','))
    AS n (id, code, ms)
ON CONFLICT DO NOTHING
