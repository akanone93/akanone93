-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.stop_step AS s SET count = s.count + 1, next_at = transaction_timestamp()
    + least(power(2, s.count), CASE WHEN s.step IN ('payments', 'exits') THEN 4 ELSE 60 END)
        * interval '1 second'
FROM trust.protection AS p
WHERE p.party_id = $1 AND s.party_id = $1 AND s.stop_no = p.stop_no AND s.state = 'repeating'
    AND s.live AND (p.stop_state = 'active'
        OR (p.stop_state = 'lifting' AND p.lift_sent_at IS NULL))
RETURNING s.party_id, s.stop_no, s.step, transaction_timestamp(), p.stop_at, p.stop_by, p.stop_reason,
    p.stop_session
