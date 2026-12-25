-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.report_step SET state = 'not_possible', reason_code = 'withdrawn',
    at = transaction_timestamp()
WHERE report_id = $1 AND state = 'repeating' AND step NOT IN ('case', 'stop')
