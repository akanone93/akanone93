-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.offer, f.party, f.running FROM market.start_marketing($1, ($2::bigint)::integer) AS f)
SELECT d.offer, d.party, d.running FROM done AS d
