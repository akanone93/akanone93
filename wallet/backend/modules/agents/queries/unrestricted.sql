-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.outlet_id, o.float_wallet_id, o.state = 'suspended' FROM agents.outlet AS o
WHERE o.float_wallet_id IS NOT NULL AND o.float_restricted <> (o.state = 'suspended')
    AND NOT (o.float_restricted AND o.state = 'closed')
ORDER BY o.outlet_id LIMIT $1
