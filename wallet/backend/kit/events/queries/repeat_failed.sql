-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Tries failed deliveries again: of one subject, or all of one subscriber.
WITH chosen AS (
    SELECT d.subscriber, d.subject FROM {module}.kit_deliveries AS d
    WHERE d.state = 'failed' AND d.subscriber = $1 AND ($2::text IS NULL OR d.subject = $2)
    ORDER BY d.subject LIMIT 1000 FOR UPDATE SKIP LOCKED
)
UPDATE {module}.kit_deliveries AS d
SET state = 'open', failed_at = NULL, attempts = 0, due_at = '-infinity'
FROM chosen WHERE d.subscriber = chosen.subscriber AND d.subject = chosen.subject
RETURNING d.subject
