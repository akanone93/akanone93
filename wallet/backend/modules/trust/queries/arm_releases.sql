-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_step (report_id, case_no, step, target, state)
SELECT r.id, r.case_no, 'release', x.movement, 'repeating'
FROM unnest($1::uuid[], $2::uuid[]) AS x(report, movement)
    JOIN trust.fraud_report AS r ON r.id = x.report
ON CONFLICT (report_id, case_no, step, target)
    DO UPDATE SET state = 'repeating'
    WHERE report_step.state <> 'repeating'
