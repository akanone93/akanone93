-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.party, f.points FROM market.finish_redemption($1, $2, $3) AS f)
SELECT d.party, d.points FROM done AS d
