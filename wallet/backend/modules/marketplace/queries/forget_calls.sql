-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.n FROM market.forget_calls($1) AS f (n))
SELECT d.n FROM done AS d
