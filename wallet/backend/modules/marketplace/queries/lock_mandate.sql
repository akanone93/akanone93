-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT l.party_id, l.partner_id, l.state
    FROM market.lock_mandate($1) AS l)
SELECT d.party_id, d.partner_id, d.state FROM done AS d
