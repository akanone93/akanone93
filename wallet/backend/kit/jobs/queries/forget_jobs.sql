-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Removes jobs that have been done for more than 7 days.
WITH past AS (
    SELECT j.id FROM {module}.kit_jobs AS j
    WHERE j.state = 'done' AND j.ended_at < transaction_timestamp() - interval '7 days'
    ORDER BY j.ended_at LIMIT 1000 FOR UPDATE SKIP LOCKED
)
DELETE FROM {module}.kit_jobs AS j USING past WHERE j.id = past.id
RETURNING j.id
