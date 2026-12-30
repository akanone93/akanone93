-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT word, currency, amount, key, movement, wallets, accounts, amounts
    FROM wallet.prepare_estate($1, $2)
)
SELECT d.word, d.currency, d.amount, d.key, d.movement, d.wallets, d.accounts, d.amounts
FROM done AS d
