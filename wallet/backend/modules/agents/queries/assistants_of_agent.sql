-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.outlet_id, a.party_id FROM agents.assistant AS a
JOIN agents.outlet AS o ON o.outlet_id = a.outlet_id
WHERE o.agent_row = $1 AND a.active
ORDER BY a.outlet_id, a.party_id
LIMIT 1000
