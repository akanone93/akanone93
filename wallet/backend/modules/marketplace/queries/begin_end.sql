-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT market.begin_end($1, ($2::bigint)::integer) AS f)
SELECT count(*) FROM done
