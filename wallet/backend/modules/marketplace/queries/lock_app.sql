-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT partner_id, kind, stoppers
    FROM market.lock_app($1)
)
SELECT d.partner_id, d.kind, d.stoppers
FROM done AS d
