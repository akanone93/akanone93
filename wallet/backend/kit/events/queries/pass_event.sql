-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The subscriber has this event. Only the present holder can say so. $5 is the end of its hold,
-- empty when it gives the subject back.
UPDATE {module}.kit_deliveries AS d
SET passed = $4, attempts = CASE WHEN $5::timestamptz IS NULL THEN 0 ELSE 1 END,
    due_at = coalesce($5, '-infinity'), event_id = NULL, kind = NULL, reason = NULL
WHERE d.subscriber = $1 AND d.subject = $2 AND d.fence = $3 AND d.state = 'open'
