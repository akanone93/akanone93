-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.id, f.referrer, f.referee FROM market.due_referrals(($1::bigint)::integer, $2) AS f)
SELECT d.id, d.referrer, d.referee FROM done AS d
