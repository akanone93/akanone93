-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet AS o SET state = $3, reason_code = $4, state_until = $5,
    lifted_by = string_to_array($6, ','), suspended_with_agent = false
FROM (SELECT p.outlet_id, p.state FROM agents.outlet AS p WHERE p.outlet_id = $1) AS old
WHERE o.outlet_id = old.outlet_id AND old.state = ANY (string_to_array($2, ','))
RETURNING old.state
