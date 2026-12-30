-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.application_id, o.agent_id, r.outlet_id
FROM agents.registration AS r
JOIN agents.outlet AS o ON o.outlet_id = r.outlet_id
JOIN agents.agent AS a ON a.row_id = o.agent_row AND a.state <> 'terminated'
WHERE r.state = 'due'
ORDER BY r.application_id
LIMIT $1
