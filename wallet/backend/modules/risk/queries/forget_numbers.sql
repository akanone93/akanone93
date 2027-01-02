-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The number of an account goes when its entry has ended by time, or was never confirmed.
UPDATE risk.reported_account AS r SET number_sealed = NULL,
    state = CASE r.state WHEN 'entered' THEN 'lapsed' ELSE 'dropped' END
WHERE r.entry_id = ANY (ARRAY(
    SELECT x.entry_id FROM risk.reported_account AS x
    WHERE x.state IN ('entered', 'proposed') AND EXISTS (SELECT FROM risk.list_entry AS e
        WHERE e.id = x.entry_id AND CASE x.state
            WHEN 'entered' THEN x.withdraw_by IS NULL AND e.expires_at <= transaction_timestamp()
            ELSE e.confirm_by <= transaction_timestamp() END)
    LIMIT $1 FOR UPDATE SKIP LOCKED))
RETURNING r.entry_id
