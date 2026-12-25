-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Tries failed jobs again: one, or all with a name.
WITH chosen AS (
    SELECT j.id FROM {module}.kit_jobs AS j
    WHERE j.state = 'failed' AND ($1::uuid IS NULL OR j.id = $1)
        AND ($2::text IS NULL OR j.name = $2)
    ORDER BY j.id LIMIT 1000 FOR UPDATE SKIP LOCKED
)
UPDATE {module}.kit_jobs AS j
SET state = 'open', ended_at = NULL, attempts = 0, due_at = '-infinity'
FROM chosen WHERE j.id = chosen.id
RETURNING j.id
