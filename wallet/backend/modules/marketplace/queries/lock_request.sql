-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT l.id, l.partner_id, l.mini_app_id, l.state, l.party_id, l.quote_id, l.movement_id,
        l.currency, l.amount, l.discount, l.payable, l.quoted
    FROM market.lock_request($1, $2) AS l
)
SELECT d.id, d.partner_id, d.mini_app_id, d.state, d.party_id, d.quote_id, d.movement_id,
    d.currency, d.amount, d.discount, d.payable, d.quoted
FROM done AS d
