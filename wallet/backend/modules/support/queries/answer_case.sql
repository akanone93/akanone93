-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'answered', outcome = $2, reason_code = $3,
    root_cause = $4, answered_by = $5, step_by = $5, step_reason = $3, waiting_since = NULL,
    reopen_window = make_interval(secs => $6::bigint)
WHERE id = $1
