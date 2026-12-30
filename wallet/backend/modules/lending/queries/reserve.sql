-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT r.granted, r.possible FROM lending.reserve($1, $2, $3, $4, $5, $6, $7, $8) AS r)
SELECT d.granted, d.possible FROM done AS d
