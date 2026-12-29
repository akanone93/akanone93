-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.reach_goal($1, $2) AS target)
SELECT d.target FROM done AS d WHERE d.target IS NOT NULL
