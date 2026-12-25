-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_pay SET looked_at = transaction_timestamp()
WHERE id IN (SELECT q.id FROM payment.auto_pay q
    WHERE q.state = 'active' AND (q.looked_on IS NULL OR q.looked_on < $2::text::date)
    ORDER BY q.looked_at NULLS FIRST LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING id, saved_id, party_id, biller_id, reference_ref, reference_hash, amount_limit, currency
