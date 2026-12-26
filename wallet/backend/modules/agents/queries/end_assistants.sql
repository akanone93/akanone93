-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.assistant AS a SET active = false
FROM agents.outlet AS o
WHERE o.outlet_id = a.outlet_id AND o.agent_row = $1 AND a.active
