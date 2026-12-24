-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.reporter, k.wallet, k.currency, k.amount, k.ends_at, k.state,
    k.free_due OR k.ends_at <= transaction_timestamp(), coalesce(m.destination, '')
FROM risk.kept AS k JOIN risk.completed AS m ON m.movement = k.movement
WHERE k.restriction = $1 LIMIT 1
