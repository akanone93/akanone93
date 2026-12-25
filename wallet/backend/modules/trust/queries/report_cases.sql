-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT report_id, case_id FROM trust.report_decision
WHERE report_id = ANY($1) ORDER BY report_id, case_no
LIMIT 2000
