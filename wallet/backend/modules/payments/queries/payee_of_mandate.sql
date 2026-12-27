-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', encode(p.payee_hash, 'hex'), 'nameRef', p.name_ref,
    'state', p.state, 'most', p.most, 'currency', p.currency, 'rhythm', p.rhythm,
    'ends', p.ends, 'approval', p.approval_id)::text
FROM payment.debit_payee p WHERE p.party_id = $1 AND p.mandate_id = $2 LIMIT 1
