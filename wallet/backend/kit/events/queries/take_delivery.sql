-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- One subject with events that a subscriber still wants. It belongs to the taker until $3.
WITH due AS (
    SELECT d.subscriber, d.subject FROM {module}.kit_deliveries AS d
    WHERE d.state = 'open' AND d.passed < d.wanted AND d.due_at <= $2 AND d.subscriber = ANY($1)
    ORDER BY d.due_at LIMIT 1 FOR UPDATE SKIP LOCKED
)
UPDATE {module}.kit_deliveries AS d
SET attempts = d.attempts + 1, fence = d.fence + 1, due_at = $3
FROM due WHERE d.subscriber = due.subscriber AND d.subject = due.subject
RETURNING d.subscriber, d.subject, d.passed, d.wanted, d.attempts, d.fence
