-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT state, shop_id
    FROM market.destination($1)
)
SELECT d.state, d.shop_id
FROM done AS d
