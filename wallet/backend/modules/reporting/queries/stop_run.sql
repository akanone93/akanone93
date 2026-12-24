-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.run SET state = $3, reason_code = $4, lease_until = NULL
WHERE id = $1 AND state = 'running' AND attempts = $2
