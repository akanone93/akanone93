-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET state = 'closed', result = 'withdrawn', step_by = $2,
    step_reason = 'withdrawn'
WHERE id = $1
