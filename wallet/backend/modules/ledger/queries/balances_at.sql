-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The last closing balance that was complete at the moment, and the lines after it.
WITH base AS MATERIALIZED (
    SELECT coalesce(max(d.business_date), date '0001-01-01') AS day FROM ledger.day AS d
    WHERE d.settled_at <= timestamptz 'epoch' + $2::bigint * interval '1 millisecond'
)
SELECT w.id, a.currency, coalesce(b.booked, 0) + s.booked
FROM unnest($1::uuid[]) WITH ORDINALITY AS w (id, place)
JOIN ledger.account AS a ON a.id = w.id
CROSS JOIN base
LEFT JOIN LATERAL (
    SELECT CASE a.normal_side WHEN 'debit' THEN c.booked_debit - c.booked_credit
        ELSE c.booked_credit - c.booked_debit END AS booked
    FROM ledger.day_balance AS c
    WHERE c.account_id = w.id AND c.business_date <= base.day
    ORDER BY c.business_date DESC LIMIT 1
) AS b ON true
CROSS JOIN LATERAL (
    SELECT coalesce(sum(CASE l.side WHEN a.normal_side THEN l.amount ELSE -l.amount END), 0)::bigint
        AS booked
    FROM ledger.line AS l WHERE l.account_id = w.id AND l.business_date > base.day
        AND l.posted_at <= timestamptz 'epoch' + $2::bigint * interval '1 millisecond'
) AS s
ORDER BY w.place LIMIT 100
