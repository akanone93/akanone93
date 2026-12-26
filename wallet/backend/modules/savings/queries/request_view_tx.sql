-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.request_view($1, $2) AS v)
SELECT d.v FROM done AS d WHERE d.v IS NOT NULL
