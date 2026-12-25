-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_step (report_id, case_no, step, target, state)
SELECT r.id, r.case_no, 'release', k.movement_id, 'repeating'
FROM trust.kept_amount AS k JOIN trust.fraud_report AS r ON r.id = k.report_id
WHERE k.report_id = $1 AND k.state IN ('asked', 'kept')
ON CONFLICT (report_id, case_no, step, target)
    DO UPDATE SET state = 'repeating', count = 0, next_at = transaction_timestamp()
