-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_pay a SET looked_at = a.looked_at FROM payment.biller b
WHERE b.id = a.biller_id AND a.id = (SELECT x.id FROM payment.auto_pay x
    WHERE x.saved_id = $1 AND ($2::text IS NULL OR x.party_id = $2)
    ORDER BY (x.state = 'cancelled'), x.created_at DESC LIMIT 1)
RETURNING a.id, a.party_id, a.state, payment.party_stopped(a.party_id), b.state
