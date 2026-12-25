-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (a.saved_id) a.saved_id, a.state, a.amount_limit, a.currency, n.id::text,
    to_char(n.pay_date, 'YYYY-MM-DD'), l.state
FROM payment.auto_pay a
LEFT JOIN LATERAL (SELECT r.id, r.pay_date FROM payment.auto_run r
    WHERE r.auto_id = a.id AND r.state = 'noticed' ORDER BY r.number DESC LIMIT 1) n ON true
LEFT JOIN LATERAL (SELECT r.state FROM payment.auto_run r
    WHERE r.auto_id = a.id AND r.state <> 'noticed' ORDER BY r.number DESC LIMIT 1) l ON true
WHERE a.party_id = $1 AND ($2::text IS NULL OR a.saved_id = $2)
ORDER BY a.saved_id, (a.state = 'cancelled'), a.created_at DESC
