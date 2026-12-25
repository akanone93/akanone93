-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Complaints and disputes of one owner, open ones first (SUP-051).
SELECT u.id, u.number, u.state, u.level, u.due, u.done, u.opened_by, u.what
FROM ((SELECT c.id, c.number, c.state, c.level, c.due, c.done, c.opened_by,
            'complaint' AS what
        FROM support.complaint AS c
        WHERE c.owner = $1 AND (c.done > $2 OR (c.done = $2 AND c.id < $3))
        ORDER BY c.done, c.id DESC LIMIT 101)
    UNION ALL
    (SELECT d.id, d.number, d.state, 1, coalesce(d.new_due_at, d.due_at),
            d.state IN ('decided', 'closed'), d.opened_by, 'dispute'
        FROM support.dispute AS d
        WHERE d.owner = $1 AND ((d.state IN ('decided', 'closed')) > $2
            OR ((d.state IN ('decided', 'closed')) = $2 AND d.id < $3))
        ORDER BY (d.state IN ('decided', 'closed')), d.id DESC LIMIT 101)) AS u
ORDER BY u.done, u.id DESC LIMIT 101
