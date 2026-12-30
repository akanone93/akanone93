-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_type, currency, amount, charges, clawback FROM pricing.commissions
WHERE movement_id = $1
LIMIT 1
