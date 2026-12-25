-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'closed', outcome = 'withdrawn',
    root_cause = coalesce(root_cause, 'withdrawn'), step_by = $2, step_reason = 'withdrawn',
    waiting_since = NULL
WHERE id = $1 AND state <> 'closed'
