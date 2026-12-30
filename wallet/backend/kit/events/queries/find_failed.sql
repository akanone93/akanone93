-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The list of failed deliveries, page by page.
SELECT d.subscriber, d.subject, d.event_id, d.kind, d.attempts, d.reason, d.failed_at,
    d.wanted - d.passed
FROM {module}.kit_deliveries AS d
WHERE d.state = 'failed' AND (d.subscriber, d.subject) > ($1, $2)
ORDER BY d.subscriber, d.subject
LIMIT 100
