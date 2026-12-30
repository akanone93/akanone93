-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT e.id, e.partner_id FROM market.expire_requests($1) AS e)
SELECT d.id, d.partner_id FROM done AS d
