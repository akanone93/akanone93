-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET settled_at = transaction_timestamp()
WHERE id IN (SELECT q.id FROM payment.purchase q
    WHERE q.state IN ('prepared', 'submitted')
        AND (q.state = 'submitted' OR q.quote_expires_at <= transaction_timestamp())
    ORDER BY q.settled_at LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING quote_id
