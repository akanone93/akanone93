-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.movement, f.party, f.points_currency, f.points, f.currency, f.value, f.target, f.offer FROM market.start_redemptions($1) AS f)
SELECT d.movement, d.party, d.points_currency, d.points, d.currency, d.value, d.target, d.offer FROM done AS d
