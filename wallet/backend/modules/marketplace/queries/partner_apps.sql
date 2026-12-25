-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT id
    FROM market.partner_apps($1)
)
SELECT d.id
FROM done AS d
