-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET state = 'deciding', other_accepts = $2, step_by = $3,
    step_reason = 'answered'
WHERE id = $1 AND state = 'waiting_other_side' AND other_due_at > transaction_timestamp()
