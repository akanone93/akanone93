-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.outlet_id FROM agents.outlet AS o WHERE o.number = $1
LIMIT 1
