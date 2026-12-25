-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT id, state
    FROM market.partner_of_party($1)
)
SELECT d.id, d.state
FROM done AS d
