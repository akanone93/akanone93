-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_run SET looked_at = transaction_timestamp()
WHERE id IN (SELECT q.id FROM payment.auto_run q
    WHERE q.state IN ('noticed', 'submitted')
        AND (q.state = 'submitted' OR q.pay_date <= $2::text::date)
    ORDER BY q.looked_at NULLS FIRST LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING id
