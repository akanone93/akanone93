-- Records that something outside or a stopped run may still take further: a deposit that is
-- waited for, a float to open, an activation or an outlet that is ready. Page by page.
SELECT a.row_id, a.party_id FROM agents.agent AS a
WHERE a.row_id > $1 AND a.state IN ('approved', 'training', 'active') AND (
    (a.state = 'approved' AND a.deposit_minor IS NOT NULL)
    OR (a.state = 'training' AND a.training_passed_at IS NOT NULL AND EXISTS (
        SELECT FROM agents.outlet AS o JOIN agents.outlet_device AS d
            ON d.outlet_id = o.outlet_id AND d.unbound_at IS NULL
        WHERE o.agent_row = a.row_id AND o.state <> 'closed'))
    OR EXISTS (SELECT FROM agents.outlet AS o JOIN agents.outlet_device AS d
            ON d.outlet_id = o.outlet_id AND d.unbound_at IS NULL
        WHERE o.agent_row = a.row_id AND o.state <> 'closed' AND (o.float_wallet_id IS NULL
            OR (o.state = 'setup' AND a.state = 'active'
                AND EXISTS (SELECT FROM agents.outlet_code AS c
                    WHERE c.outlet_id = o.outlet_id AND c.voided_at IS NULL)
                AND EXISTS (SELECT FROM agents.visit AS v
                    WHERE v.outlet_id = o.outlet_id AND v.result = 'passed')))))
ORDER BY a.row_id
LIMIT $2
