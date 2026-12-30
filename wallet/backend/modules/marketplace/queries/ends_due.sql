-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.partner_id FROM market.partner_end AS e
WHERE NOT e.wound_down ORDER BY e.refund_until LIMIT $1
