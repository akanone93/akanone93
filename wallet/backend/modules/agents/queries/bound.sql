-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT FROM agents.outlet_device AS d
    WHERE d.device_id = $1 AND d.outlet_id = $2 AND d.unbound_at IS NULL)
LIMIT 1
