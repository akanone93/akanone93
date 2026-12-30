-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT t.outcome, t.movement
    FROM market.take_charge($1, $2, $3, $4, $5, $6) AS t)
SELECT d.outcome, d.movement FROM done AS d
