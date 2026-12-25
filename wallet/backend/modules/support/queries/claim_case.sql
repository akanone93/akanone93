-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'checking', assignee = $2, step_by = $2,
    step_reason = NULL
WHERE id = $1 AND state IN ('received', 'reopened')
