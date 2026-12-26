-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.outcome, f.discount FROM market.try_coupon($1, $2, $3, $4, $5, ($6::bigint)::integer) AS f)
SELECT d.outcome, d.discount FROM done AS d
