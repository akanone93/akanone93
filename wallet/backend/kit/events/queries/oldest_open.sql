-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The time of the oldest event that a subscriber has not got yet, also of one that failed.
SELECT min(o.at) FROM (
    SELECT d.subject, d.passed, d.wanted FROM {module}.kit_deliveries AS d
    WHERE d.subscriber = $1 AND d.state = 'open' AND d.passed < d.wanted
    UNION ALL
    SELECT d.subject, d.passed, d.wanted FROM {module}.kit_deliveries AS d
    WHERE d.subscriber = $1 AND d.state = 'failed'
) AS waiting
JOIN {module}.kit_outbox AS o ON o.subject = waiting.subject
    AND o.sequence > waiting.passed AND o.sequence <= waiting.wanted
LIMIT 1
