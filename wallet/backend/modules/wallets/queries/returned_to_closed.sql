-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT word, item FROM wallet.returned_to_closed($1, $2, $3)
)
SELECT d.word, d.item FROM done AS d
