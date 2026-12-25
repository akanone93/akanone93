-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_step (report_id, case_no, step, target, state)
SELECT r.id, r.case_no, 'release', $2, 'repeating' FROM trust.fraud_report AS r WHERE r.id = $1
ON CONFLICT (report_id, case_no, step, target)
    DO UPDATE SET state = 'repeating', count = 0, next_at = transaction_timestamp()
