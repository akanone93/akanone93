-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.biller_id, l.reference_ref, l.reference_hash, l.reference_masked,
    l.customer_name_masked, l.bill_no, l.amount_due, l.currency, l.due_date::text,
    l.expires_at > transaction_timestamp()
FROM payment.bill_lookup l WHERE l.id = $1 AND l.party_id = $2
LIMIT 1
