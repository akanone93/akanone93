-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet AS o SET state = 'open'
WHERE o.agent_row = $1 AND o.state = 'setup'
    AND EXISTS (SELECT FROM agents.outlet_device AS d
        WHERE d.outlet_id = o.outlet_id AND d.unbound_at IS NULL)
    AND EXISTS (SELECT FROM agents.outlet_code AS c
        WHERE c.outlet_id = o.outlet_id AND c.voided_at IS NULL)
    AND EXISTS (SELECT FROM agents.visit AS v
        WHERE v.outlet_id = o.outlet_id AND v.result = 'passed')
RETURNING o.outlet_id
