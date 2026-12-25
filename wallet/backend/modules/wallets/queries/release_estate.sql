-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT word, estate, currency, total
    FROM wallet.release_estate($1, $2, $3, $4, $5, $6, $7, $8, $9)
)
SELECT d.word, d.estate, d.currency, d.total FROM done AS d
