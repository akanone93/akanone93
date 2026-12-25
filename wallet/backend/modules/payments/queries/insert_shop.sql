-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.purchase (id, party_id, kind, merchant_id, shop_id, till_id, code_id,
    single_use, bill_key, numbered, partial, amount, currency, tip, note_ref, quote_id,
    quote_expires_at, returns_token, returns_receipt)
VALUES ($1, $2, 'merchant', $3, $4, $5, $6, $7, $8, $7, false, $9, $10, $11, $12, $13,
    $14::text::timestamptz, false, false)
