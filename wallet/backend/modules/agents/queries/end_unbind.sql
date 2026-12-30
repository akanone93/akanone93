-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet_device AS d SET unbound_at = $2
FROM agents.outlet AS o
WHERE o.outlet_id = d.outlet_id AND o.agent_row = $1 AND d.unbound_at IS NULL
