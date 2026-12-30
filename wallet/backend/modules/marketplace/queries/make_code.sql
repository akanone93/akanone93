-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT m.outcome, m.code, m.expires
    FROM market.make_code($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) AS m)
SELECT d.outcome, d.code, d.expires FROM done AS d
