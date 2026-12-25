-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.kind, p.biller_id, p.target_masked, p.amount, p.currency, p.state, p.movement_id,
    p.official_receipt_no, p.biller_ref, p.merchant_id,
    to_char(p.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
FROM payment.purchase p
WHERE p.party_id = $1 AND ($2::uuid IS NULL OR (p.created_at, p.id) <
    (SELECT q.created_at, q.id FROM payment.purchase q WHERE q.id = $2 AND q.party_id = $1))
ORDER BY p.created_at DESC, p.id DESC LIMIT $3
