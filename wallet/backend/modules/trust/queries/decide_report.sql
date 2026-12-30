-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_report SET state = 'decided', result = $3, case_id = $2,
    decided_at = transaction_timestamp(), close_check_at = transaction_timestamp()
WHERE id = $1 AND state = 'open' AND (case_id IS NULL OR case_id = $2)
    AND NOT EXISTS (SELECT 1 FROM trust.report_decision AS d WHERE d.case_id = $2)
