-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT report_id, case_no, step, target, state, reason_code, reference, at
FROM trust.report_step WHERE report_id = ANY($1) ORDER BY report_id, case_no, step, target
LIMIT 10000
