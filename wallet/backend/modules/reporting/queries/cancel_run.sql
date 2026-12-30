-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.run SET state = 'cancelled', lease_until = NULL
WHERE id = $1 AND requested_by = $2 AND state IN ('queued', 'running')
