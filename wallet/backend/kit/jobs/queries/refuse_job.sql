-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The present holder has not done the job. It is tried again at $4, or stands in the list of
-- failed jobs if that is empty.
UPDATE {module}.kit_jobs AS j
SET reason = $3, due_at = coalesce($4, j.due_at),
    state = CASE WHEN $4::timestamptz IS NULL THEN 'failed' ELSE 'open' END,
    ended_at = CASE WHEN $4::timestamptz IS NULL THEN transaction_timestamp() END
WHERE j.id = $1 AND j.fence = $2 AND j.state = 'open'
