-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT m.outcome, m.movement, m.payment, m.party
    FROM market.reserve_refund($1, $2, $3, $4, $5, $6, $7) AS m)
SELECT d.outcome, d.movement, d.payment, d.party FROM done AS d
