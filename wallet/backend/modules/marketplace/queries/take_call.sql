-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT market.take_call($1, ($2::text)::timestamptz, $3, ($4::bigint)::integer) AS f)
SELECT d.f FROM done AS d
