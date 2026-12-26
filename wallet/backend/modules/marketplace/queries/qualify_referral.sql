-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT market.qualify_referral($1, $2, $3, $4, $5, $6, $7, ($8::bigint)::integer, ($9::text)::timestamptz) AS f)
SELECT count(*) FROM done
