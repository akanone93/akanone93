-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', encode(p.payee_hash, 'hex'), 'nameRef', p.name_ref,
    'mandate', p.mandate_id, 'state', p.state)::text
FROM payment.debit_payee p WHERE p.party_id = $1 ORDER BY p.payee_hash LIMIT 100
