-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.purchase (id, party_id, kind, biller_id, product_id, lookup_id,
    returns_token, returns_receipt, target_ref, target_hash, target_masked, bill_key, numbered,
    partial, amount, currency, quote_id, quote_expires_at, asked_by)
SELECT $1, $2, $3, b.id, $5, $6, b.returns_token, b.returns_receipt, $7, $8, $9, $10, $11,
    b.partial_allowed, $12, b.currency, $13, $14::text::timestamptz, $16
FROM payment.biller b WHERE b.id = $4 AND b.currency = $15
