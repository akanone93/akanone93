-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.number, o.public_name FROM agents.outlet AS o WHERE o.outlet_id = $1
LIMIT 1
