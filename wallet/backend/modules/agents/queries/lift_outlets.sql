-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet AS o SET state = CASE WHEN EXISTS (SELECT FROM agents.outlet_device AS d
        WHERE d.outlet_id = o.outlet_id AND d.unbound_at IS NULL)
    AND EXISTS (SELECT FROM agents.visit AS v WHERE v.outlet_id = o.outlet_id
        AND v.result = 'passed') THEN 'open' ELSE 'setup' END,
    reason_code = NULL, lifted_by = string_to_array($2, ','), suspended_with_agent = false
WHERE o.agent_row = $1 AND o.state = 'suspended' AND o.suspended_with_agent
RETURNING o.outlet_id
