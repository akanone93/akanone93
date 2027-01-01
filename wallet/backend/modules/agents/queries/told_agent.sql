-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The agent of an agent or outlet ID, with the one above.
SELECT a.party_id, a.super_agent_id FROM agents.agent AS a
LEFT JOIN agents.outlet AS o ON o.agent_row = a.row_id AND o.outlet_id = $1
WHERE a.party_id = $1 OR o.outlet_id IS NOT NULL
ORDER BY o.outlet_id IS NULL, a.row_id DESC
LIMIT 1
