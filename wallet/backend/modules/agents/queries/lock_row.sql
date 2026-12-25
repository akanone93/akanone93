-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.outlet_id, o.state FROM agents.outlet AS o WHERE o.outlet_id = $1 ORDER BY 1 FOR UPDATE
