-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT market.add_key($1, $2, $3, $4) AS f)
SELECT d.f FROM done AS d
