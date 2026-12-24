-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.maintenance SET state = $2, changed_by = $3, reason = $4
WHERE id = $1 AND state IN ('announced', 'running')
RETURNING state
