-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.party, f.offer, f.benefit, f.currency, f.value, f.points, f.to_shop FROM market.finish_reward($1, $2, ($3::bigint)::integer, $4) AS f)
SELECT d.party, d.offer, d.benefit, d.currency, d.value, d.points, d.to_shop FROM done AS d
