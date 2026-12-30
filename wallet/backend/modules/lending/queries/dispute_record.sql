-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.bureau_record SET state = 'disputed', dispute_reason_code = $3,
    due_at = transaction_timestamp() + make_interval(days => $4)
WHERE loan_id = $1 AND period = $2 AND state = 'sent'
RETURNING to_char(due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
