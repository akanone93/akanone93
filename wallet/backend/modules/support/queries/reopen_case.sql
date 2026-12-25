-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'reopened', reopen_due_at = $2, assignee = NULL,
    claim_alerted_at = NULL, late_alerted_at = NULL, overdue_at = NULL,
    overdue_alerted_at = NULL, notice_sent_at = NULL, step_by = $3, step_reason = 'reopened'
WHERE id = $1 AND state = 'answered' AND reopened_at IS NULL
    AND answered_at > transaction_timestamp() - make_interval(secs => $4::bigint)
