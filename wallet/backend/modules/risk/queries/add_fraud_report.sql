-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.fraud_report (case_id, report)
SELECT case_id, $2 FROM risk.fraud_deadline WHERE case_id = $1
ON CONFLICT (case_id) DO NOTHING
