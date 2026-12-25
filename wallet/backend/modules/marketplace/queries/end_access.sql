-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT e.scope, e.customer_no
    FROM market.end_access($1, $2, $3, $4, $5) AS e)
SELECT d.scope, d.customer_no FROM done AS d
