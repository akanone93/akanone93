-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What became of a job, and under which fence.
SELECT j.state, j.fence FROM {module}.kit_jobs AS j WHERE j.id = $1 LIMIT 1
