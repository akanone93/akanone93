-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT u.currency, sum(u.amount)::bigint FROM wallet.unclaimed AS u
WHERE u.list_id = $1 GROUP BY u.currency ORDER BY u.currency LIMIT 100
