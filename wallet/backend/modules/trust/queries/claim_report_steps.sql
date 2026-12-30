-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.report_step SET count = count + 1,
    next_at = transaction_timestamp() + least(power(2, count), 30) * interval '1 second'
WHERE report_id = $1 AND state = 'repeating'
RETURNING report_id, case_no, step, target
