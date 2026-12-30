-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM agents.outlet AS o WHERE o.agent_row = $1 AND o.state <> 'closed'
LIMIT 1
