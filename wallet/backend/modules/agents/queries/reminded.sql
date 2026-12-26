UPDATE agents.agent AS a SET training_reminded_for = a.training_due_at
FROM unnest(string_to_array($1, ','), string_to_array($2, ',')) AS n (id, ms)
WHERE a.row_id = n.id::bigint AND date_trunc('milliseconds', a.training_due_at) = 'epoch'::timestamptz + n.ms::bigint * interval '1 millisecond'
