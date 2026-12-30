-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase p SET asks = p.asks + 1,
    next_ask_at = transaction_timestamp() + make_interval(secs => $2::bigint)
WHERE p.id IN (SELECT q.id FROM payment.purchase q
    WHERE q.next_ask_at <= transaction_timestamp()
    ORDER BY q.next_ask_at LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING p.id, p.party_id, p.biller_id, p.movement_id, p.returns_token, p.returns_receipt,
    p.asks, p.official_receipt_no IS NOT NULL,
    floor(extract(epoch FROM transaction_timestamp() - p.paid_at))::bigint,
    (SELECT t.state FROM payment.token t WHERE t.purchase_id = p.id)
