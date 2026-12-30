-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Holds the row of a job that is not done until the end of the transaction.
UPDATE {module}.kit_jobs AS j SET due_at = j.due_at
WHERE j.name = $1 AND j.key = $2 AND j.state <> 'done'
