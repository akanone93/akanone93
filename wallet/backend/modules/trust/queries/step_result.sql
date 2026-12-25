-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.report_step SET state = $5, reason_code = $6, reference = $7, at = transaction_timestamp()
WHERE report_id = $1 AND case_no = $2 AND step = $3 AND target = $4 AND state = 'repeating'
