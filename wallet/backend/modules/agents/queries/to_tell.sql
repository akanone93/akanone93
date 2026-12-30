SELECT a.row_id, a.party_id, n.code, 'epoch'::timestamptz + n.ms::bigint * interval '1 millisecond'
FROM unnest(string_to_array($1, ','), string_to_array($2, ',')) AS n (code, ms)
JOIN agents.agent AS a ON a.class_code = n.code
WHERE a.row_id > $3 AND a.state IN ('approved', 'training', 'active', 'suspended')
    AND NOT EXISTS (SELECT FROM agents.class_notice AS c WHERE c.agent_row = a.row_id
        AND c.class_code = n.code AND c.from_at = 'epoch'::timestamptz + n.ms::bigint * interval '1 millisecond')
ORDER BY a.row_id, n.ms
LIMIT $4
