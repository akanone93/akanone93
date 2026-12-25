-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_step (report_id, case_no, step, target, state, reason_code)
SELECT r.id, r.case_no, x.step, x.target, x.state, x.reason
FROM jsonb_to_recordset($2::text::jsonb) AS x(step text, target uuid, state text, reason text),
    trust.fraud_report AS r
WHERE r.id = $1
ON CONFLICT DO NOTHING
