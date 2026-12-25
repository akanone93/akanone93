-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'escalated', level = 2, step_by = $2,
    step_reason = $3, waiting_since = NULL
WHERE id = $1 AND state IN ('received', 'checking', 'waiting_customer', 'reopened')
