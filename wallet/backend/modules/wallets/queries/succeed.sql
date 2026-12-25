-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT * FROM wallet.succeed($1, $2, $3)
)
SELECT d.word, d.successor, d.kind, d.owner, d.to_currency, d.old_amount, d.new_amount, d.account
FROM done AS d
