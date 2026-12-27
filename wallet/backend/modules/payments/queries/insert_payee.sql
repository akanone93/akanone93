-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.debit_payee (party_id, payee_hash, name_hash, name_ref, mandate_id,
    state, most, currency, rhythm, ends, mandate_ref)
SELECT $1, $2, $3, $4, $5,
    CASE WHEN EXISTS (SELECT 1 FROM payment.debit_payee o
        WHERE o.party_id = $1 AND o.name_hash = $3 AND o.state = 'blocked')
    THEN 'blocked' ELSE 'asked' END, $6, $7, $8, $9::text::date, $10
ON CONFLICT (party_id, payee_hash) DO NOTHING
