-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Ends a job whose reason is gone, whoever holds it.
UPDATE {module}.kit_jobs AS j
SET state = 'done', fence = j.fence + 1, ended_at = transaction_timestamp()
WHERE j.name = $1 AND j.key = $2 AND j.state <> 'done'
