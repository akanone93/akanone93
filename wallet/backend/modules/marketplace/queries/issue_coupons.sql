-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.offer FROM market.issue_coupons($1, $2, $3, $4, $5, $6, $7, ($8::text)::timestamptz, $9, $10, $11) AS f)
SELECT d.offer FROM done AS d
