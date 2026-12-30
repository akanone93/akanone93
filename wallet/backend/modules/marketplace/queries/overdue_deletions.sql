-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT o.partner_id FROM market.overdue_deletions($1) AS o)
SELECT d.partner_id FROM done AS d
