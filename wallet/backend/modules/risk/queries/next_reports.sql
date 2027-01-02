-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What the register has to hear now. The attempt counts before it is made, so that a crash or a
-- lost answer leaves a trace. Another instance takes other rows.
UPDATE risk.reported_account AS r SET attempts = r.attempts + 1,
    next_at = transaction_timestamp()
        + least(30 * power(2, least(r.attempts, 8)), 300) * interval '1 second'
WHERE r.entry_id = ANY (ARRAY(
    SELECT x.entry_id FROM risk.reported_account AS x
    WHERE x.told_at IS NULL AND x.next_at <= transaction_timestamp()
        AND (x.state IN ('due', 'withdrawn') OR x.state = 'entered' AND x.withdraw_by IS NOT NULL)
    ORDER BY x.next_at LIMIT $1 FOR UPDATE SKIP LOCKED))
RETURNING r.entry_id, r.state, r.institution, r.number_sealed, r.reason_code,
    coalesce(CASE r.state WHEN 'due' THEN r.due_at ELSE r.withdraw_by END
        <= transaction_timestamp(), false)
