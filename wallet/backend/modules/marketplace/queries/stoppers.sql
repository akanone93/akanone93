-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT stoppers
    FROM market.lock_stoppers($1, $2)
)
SELECT d.stoppers
FROM done AS d
