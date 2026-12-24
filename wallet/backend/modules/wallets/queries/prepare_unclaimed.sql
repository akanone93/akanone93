-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT word, step, debit, credit, currency, amount, key, movement, wallet FROM wallet.prepare_unclaimed($1)
)
SELECT d.word, d.step, d.debit, d.credit, d.currency, d.amount, d.key, d.movement, d.wallet FROM done AS d
