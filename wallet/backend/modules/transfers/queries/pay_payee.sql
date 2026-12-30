-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.payee p SET
    payment_count = (SELECT count(*) FROM transfer.prepared d
        JOIN transfer.completed c ON c.quote_id = d.quote_id WHERE d.payee_id = p.id),
    first_paid_at = coalesce(p.first_paid_at, transaction_timestamp()),
    last_paid_at = transaction_timestamp(),
    state = CASE WHEN p.state = 'new' THEN 'confirmed' ELSE p.state END, etag = p.etag + 1
WHERE p.id = (SELECT d.payee_id FROM transfer.prepared d WHERE d.quote_id = $1)
    AND p.state <> 'removed'
