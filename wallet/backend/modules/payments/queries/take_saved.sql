-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.saved_biller SET looked_at = transaction_timestamp()
WHERE id IN (SELECT q.id FROM payment.saved_biller q
    WHERE q.reminders AND NOT q.removed
        AND (q.looked_on IS NULL OR q.looked_on < $2::text::date)
        AND NOT EXISTS (SELECT 1 FROM payment.stopped_party s
            WHERE s.party_id = q.party_id AND s.stopped)
    ORDER BY q.looked_at NULLS FIRST LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING id, biller_id, reference_ref, reference_hash, party_id
