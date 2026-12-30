-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT receiver, code, account, amount FROM pricing.commission_taxes
WHERE movement_id = $1
ORDER BY receiver, code
LIMIT 1000
