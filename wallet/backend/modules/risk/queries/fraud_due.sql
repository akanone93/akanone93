-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.case_id, to_char(d.due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
FROM risk.fraud_deadline AS d
WHERE d.alert_at <= transaction_timestamp()
    AND NOT EXISTS (SELECT FROM risk.fraud_report AS r WHERE r.case_id = d.case_id)
ORDER BY d.due_at LIMIT $1
