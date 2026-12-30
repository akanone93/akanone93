-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The present holder keeps the job until $3.
UPDATE {module}.kit_jobs AS j SET due_at = $3
WHERE j.id = $1 AND j.fence = $2 AND j.state = 'open'
