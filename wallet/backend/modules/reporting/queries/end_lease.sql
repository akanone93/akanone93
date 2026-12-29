-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.job_lease SET held_until = timestamptz 'epoch'
WHERE job = $1 AND holder = $2
