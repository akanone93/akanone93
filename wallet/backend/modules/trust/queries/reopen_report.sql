-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_report SET state = 'open', result = NULL, decided_at = NULL,
    case_no = case_no + 1, case_id = NULL,
    decide_by = transaction_timestamp() + $2::bigint * interval '1 second'
WHERE id = $1 AND state = 'decided'
