-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_step (report_id, case_no, step, target, state)
SELECT r.id, r.case_no, 'keep', x.movement, 'repeating'
FROM unnest($2::uuid[]) AS x(movement), trust.fraud_report AS r
WHERE r.id = $1
ON CONFLICT (report_id, case_no, step, target)
    DO UPDATE SET state = 'repeating', reason_code = NULL, count = 0,
        next_at = transaction_timestamp()
