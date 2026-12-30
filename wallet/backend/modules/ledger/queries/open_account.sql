-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH opened AS MATERIALIZED (
    SELECT ledger.open_account($1, $2, $3, $4, $5, $6, $7, $8, $9) AS id
)
SELECT o.id FROM opened AS o
