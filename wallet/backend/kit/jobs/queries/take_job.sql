-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- One job that is due. It belongs to the taker until the time $3 that stands with its name.
WITH due AS (
    SELECT j.id, j.name FROM {module}.kit_jobs AS j
    WHERE j.state = 'open' AND j.due_at <= $4 AND j.name = ANY($1)
    ORDER BY j.due_at LIMIT 1 FOR UPDATE SKIP LOCKED
)
UPDATE {module}.kit_jobs AS j
SET attempts = j.attempts + 1, fence = j.fence + 1, due_at = held.until
FROM due JOIN unnest($2::text[], $3::timestamptz[]) AS held (name, until) ON held.name = due.name
WHERE j.id = due.id
RETURNING j.id, j.name, j.key, j.content, j.trace, j.attempts, j.fence, sha256(j.content)
