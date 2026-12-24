-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The list of failed jobs, page by page, oldest first.
SELECT j.id, j.name, j.key, j.attempts, j.reason, j.ended_at
FROM {module}.kit_jobs AS j
WHERE j.state = 'failed' AND j.id > $1
ORDER BY j.id
LIMIT 100
