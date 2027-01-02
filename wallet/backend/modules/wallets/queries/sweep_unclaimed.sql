-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT item, wallet, currency, amount FROM wallet.sweep_unclaimed($1, $2, $3)
)
SELECT d.item, d.wallet, d.currency, d.amount FROM done AS d ORDER BY d.wallet
