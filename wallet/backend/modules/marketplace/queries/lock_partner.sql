-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party_id, state, stoppers, overdue
    FROM market.lock_partner($1)
)
SELECT d.party_id, d.state, d.stoppers, d.overdue
FROM done AS d
