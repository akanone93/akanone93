-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.agent_id FROM agents.outlet AS o WHERE o.outlet_id = $1
UNION SELECT a.party_id FROM agents.assistant AS a WHERE a.outlet_id = $1 AND a.active
LIMIT 200
