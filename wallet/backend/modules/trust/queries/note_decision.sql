-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_decision (report_id, case_no, party_id, reported_by, case_id, result)
SELECT r.id, r.case_no, r.party_id, r.reported_by, r.case_id, r.result
FROM trust.fraud_report AS r WHERE r.id = $1
