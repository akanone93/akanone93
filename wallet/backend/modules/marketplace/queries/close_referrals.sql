-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.id, f.referrer, f.referee, f.state FROM market.close_referrals($1) AS f)
SELECT d.id, d.referrer, d.referee, d.state FROM done AS d
