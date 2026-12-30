-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.debit (id, party_id, payee_hash, external_ref, content, mandate_ref,
    amount, currency, day)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::date)
