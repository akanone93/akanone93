-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.movement, f.benefit, f.party, f.shop, f.currency, f.amount FROM market.start_rewards($1) AS f)
SELECT d.movement, d.benefit, d.party, d.shop, d.currency, d.amount FROM done AS d
