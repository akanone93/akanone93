-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM agents.assistant AS s JOIN agents.outlet AS o ON o.outlet_id = s.outlet_id
WHERE o.agent_row = $1 AND s.active AND s.party_id <> $2
LIMIT 1
