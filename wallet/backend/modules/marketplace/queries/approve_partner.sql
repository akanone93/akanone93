-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET state = 'approved', approved_by = $2, approved_second = $3,
    changed_by = $2, changed_second = $3, reason_code = $4, currency = $5,
    limit_payment = $6, limit_day = $7, limit_mandate = $8, fee_code = $9,
    level_availability = ($10::bigint[])[1], level_errors = ($10::bigint[])[2],
    level_success = ($10::bigint[])[3], level_complaints = ($10::bigint[])[4]
WHERE id = $1 AND state = 'checking'
