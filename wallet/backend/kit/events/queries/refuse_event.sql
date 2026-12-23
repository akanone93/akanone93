-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The subscriber does not have this event. It is tried again at $7, or stands in the list of
-- failed deliveries since $8.
UPDATE {module}.kit_deliveries AS d
SET event_id = $4, kind = $5, reason = $6, due_at = coalesce($7, d.due_at),
    failed_at = $8, state = CASE WHEN $8::timestamptz IS NULL THEN 'open' ELSE 'failed' END
WHERE d.subscriber = $1 AND d.subject = $2 AND d.fence = $3 AND d.state = 'open'
