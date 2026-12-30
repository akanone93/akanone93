-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.outlet_id, o.state, o.float_wallet_id, EXISTS (SELECT FROM agents.outlet_device AS d
    WHERE d.outlet_id = o.outlet_id AND d.unbound_at IS NULL)
FROM agents.outlet AS o WHERE o.agent_row = $1 ORDER BY o.outlet_id
LIMIT 1000
