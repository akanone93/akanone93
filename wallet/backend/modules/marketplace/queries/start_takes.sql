-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.movement, f.party, f.currency, f.points FROM market.start_takes($1) AS f)
SELECT d.movement, d.party, d.currency, d.points FROM done AS d
