-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.group_view($1) AS v)
SELECT d.v FROM done AS d WHERE d.v IS NOT NULL
