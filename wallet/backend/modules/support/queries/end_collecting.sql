-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET state = $2, step_by = 'system', step_reason = 'collected'
WHERE id = $1 AND state = 'collecting'
