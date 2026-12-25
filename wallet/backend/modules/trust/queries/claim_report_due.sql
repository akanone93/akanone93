-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.report_step AS s SET count = s.count + 1,
    next_at = transaction_timestamp() + least(power(2, s.count), 30) * interval '1 second'
FROM (SELECT d.report_id, d.case_no, d.step, d.target FROM trust.report_step AS d
    WHERE d.state = 'repeating' AND d.next_at <= transaction_timestamp()
    ORDER BY d.count, d.next_at LIMIT $1 FOR UPDATE SKIP LOCKED) AS due
WHERE s.report_id = due.report_id AND s.case_no = due.case_no AND s.step = due.step
    AND s.target = due.target
RETURNING s.report_id, s.case_no, s.step, s.target
