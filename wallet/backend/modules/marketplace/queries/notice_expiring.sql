-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.party, f.points, f.day FROM market.notice_expiring(($1::bigint)::integer, $2) AS f)
SELECT d.party, d.points, d.day FROM done AS d
