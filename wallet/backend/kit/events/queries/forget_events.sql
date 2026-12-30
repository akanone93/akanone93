-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Removes events that every subscriber has and that are older than $1.
WITH past AS (
    SELECT o.id FROM {module}.kit_outbox AS o
    WHERE o.at < $1 AND NOT EXISTS (
        SELECT 1 FROM {module}.kit_deliveries AS d
        WHERE d.subject = o.subject AND d.passed < o.sequence AND d.wanted >= o.sequence)
    ORDER BY o.at LIMIT 1000 FOR UPDATE SKIP LOCKED
)
DELETE FROM {module}.kit_outbox AS o USING past WHERE o.id = past.id
RETURNING o.id
