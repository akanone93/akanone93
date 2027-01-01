-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.program_payment SET looked_at = transaction_timestamp()
WHERE id IN (SELECT o.id FROM payment.program_payment AS o
    WHERE o.state IN ('sending', 'accepted')
        OR (o.state = 'waiting' AND o.answer_until <= transaction_timestamp())
    ORDER BY o.looked_at NULLS FIRST LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING id
