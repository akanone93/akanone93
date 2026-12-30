-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.customer_id FROM agents.cash_service AS s WHERE s.movement_id = $1
LIMIT 1
