-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', d.id, 'nameRef', p.name_ref, 'amount', d.amount,
    'currency', d.currency, 'day', d.day, 'state', d.state, 'until', d.reclaim_until)::text
FROM payment.debit d
JOIN payment.debit_payee p ON p.party_id = d.party_id AND p.payee_hash = d.payee_hash
WHERE d.party_id = $1 AND ($2::uuid IS NULL OR d.id > $2) ORDER BY d.id LIMIT $3
