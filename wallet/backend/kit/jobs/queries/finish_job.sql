-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The present holder has done the job.
UPDATE {module}.kit_jobs AS j
SET state = 'done', reason = NULL, ended_at = transaction_timestamp()
WHERE j.id = $1 AND j.fence = $2 AND j.state = 'open'
