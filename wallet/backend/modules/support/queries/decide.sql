-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET state = 'decided', round = round + 1, result = $2,
    result_amount = $3, reason_code = $4, decided_by = $5, decided_second = $6,
    four_eyes_above = $7, appeal_window = make_interval(secs => $8::bigint),
    execution_due_at = $9, execution_raised_at = NULL, step_by = $5, step_reason = $4
WHERE id = $1 AND state = 'deciding'
