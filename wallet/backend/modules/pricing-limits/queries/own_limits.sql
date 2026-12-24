-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT group_code, period, amount, currency, waiting_amount, pricing.ms(waiting_from)
FROM pricing.own_limits WHERE party = $1
ORDER BY group_code, period
LIMIT 1000
