-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id
FROM market.partner AS p
JOIN market.partner_end AS e ON e.partner_id = p.id
    AND e.refund_until > transaction_timestamp()
JOIN market.access AS a ON a.partner_id = p.id AND a.customer_no = $2
WHERE p.party_id = $1 AND p.state = 'ended'
LIMIT 1
