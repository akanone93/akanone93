-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT partner_id, partner_state, stopped
    FROM market.gate($1)
)
SELECT d.partner_id, d.partner_state, d.stopped
FROM done AS d
