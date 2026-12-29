-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT savings.change_goal($1, $2, $3, $4, $5, $6, $7, $8) AS outcome
)
SELECT d.outcome FROM done AS d
