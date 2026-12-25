-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_step (report_id, case_no, step, target, state)
SELECT r.id, r.case_no, 'join', '00000000-0000-0000-0000-000000000000', 'repeating'
FROM trust.fraud_report AS r
WHERE r.id = $1 AND EXISTS (SELECT 1 FROM trust.report_payment AS mine
    JOIN trust.report_payment AS other ON other.receiver = mine.receiver AND other.live
        AND other.party_id <> mine.party_id
    JOIN trust.fraud_report AS o ON o.id = other.report_id
        AND o.created_at > transaction_timestamp() - interval '7 days'
    WHERE mine.report_id = r.id)
ON CONFLICT (report_id, case_no, step, target)
    DO UPDATE SET state = 'repeating', count = 0, next_at = transaction_timestamp()
