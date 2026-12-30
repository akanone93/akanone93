-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.party_id, p.amount, p.currency, x.received, x.received_currency,
    x.return_rate_rule = 'original'
FROM transfer.remittance r
JOIN transfer.remit_quote x ON x.quote_id = r.quote_id
JOIN transfer.prepared p ON p.quote_id = r.quote_id
WHERE r.movement_id = $1 AND r.state = 'returned'
    AND NOT EXISTS (SELECT 1 FROM transfer.remit_return d WHERE d.movement_id = r.movement_id)
LIMIT 1
