-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.stop_step AS s SET count = s.count + 1, next_at = transaction_timestamp()
    + least(power(2, s.count), CASE WHEN s.step IN ('payments', 'exits') THEN 4 ELSE 60 END)
        * interval '1 second'
FROM (
    SELECT d.party_id, d.stop_no, d.step FROM trust.stop_step AS d
    WHERE d.state = 'repeating' AND d.live AND d.next_at <= transaction_timestamp()
        AND EXISTS (SELECT 1 FROM trust.protection AS a
            WHERE a.party_id = d.party_id AND a.stop_no = d.stop_no AND (a.stop_state = 'active'
                OR (a.stop_state = 'lifting' AND a.lift_sent_at IS NULL)))
    ORDER BY d.count, d.next_at LIMIT $1
    FOR UPDATE SKIP LOCKED
) AS due, trust.protection AS p
WHERE s.party_id = due.party_id AND s.stop_no = due.stop_no AND s.step = due.step
    AND p.party_id = due.party_id
RETURNING s.party_id, s.stop_no, s.step, transaction_timestamp(), p.stop_at, p.stop_by, p.stop_reason,
    p.stop_session
