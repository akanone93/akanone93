-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.report_step SET state = 'not_possible', reason_code = 'too_late',
    at = transaction_timestamp()
WHERE report_id = $1 AND step = 'keep' AND target = $2 AND state = 'repeating'
