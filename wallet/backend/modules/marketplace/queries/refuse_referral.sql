-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT market.refuse_referral($1, $2) AS f)
SELECT d.f FROM done AS d
