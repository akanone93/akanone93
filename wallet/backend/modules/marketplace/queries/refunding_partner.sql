-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.state, p.state <> 'ended' OR e.refund_until > transaction_timestamp()
FROM market.payment_request AS r
JOIN market.partner AS p ON p.id = r.partner_id
LEFT JOIN market.partner_end AS e ON e.partner_id = p.id
WHERE r.id = $2 AND p.party_id = $1
LIMIT 1
