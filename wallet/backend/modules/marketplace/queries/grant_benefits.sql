-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.offer, f.outcome FROM market.grant_benefits($1, $2, $3, $4, $5, $6, $7, $8, ($9::text)::timestamptz, $10, $11, $12) AS f)
SELECT d.offer, d.outcome FROM done AS d
