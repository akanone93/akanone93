-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT m.outcome, m.request_id, m.expires
    FROM market.request_payment($1, $2, $3, $4, $5, $6, $7, $8, $9) AS m)
SELECT d.outcome, d.request_id, d.expires FROM done AS d
