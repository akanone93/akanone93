-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT word, successor, kind, owner, to_currency, old_amount, new_amount, account
    FROM wallet.succeed($1, $2, $3)
)
SELECT d.word, d.successor, d.kind, d.owner, d.to_currency, d.old_amount, d.new_amount, d.account
FROM done AS d
